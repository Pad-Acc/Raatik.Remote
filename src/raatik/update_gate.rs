//! The cross-process gate between remote sessions and the installation of an update (UP-C05).
//!
//! One file in the installation folder, one byte range: every session holds a shared lock from
//! before its transport starts until the transport ends, the elevated update worker holds the
//! exclusive one for its whole transaction. The kernel drops a lock with its handle, so a
//! crashed owner never leaves the gate closed.

#[cfg(windows)]
pub use win::*;

/// Shown to the user, and translated, when a session starts while an update is being installed.
/// `check_if_retry` treats it as retryable: keep words like "failed" out of it.
pub const UPDATE_IN_PROGRESS: &str = "An update is being installed. Please try again.";

#[cfg(not(windows))]
pub struct ConnectionLease;

/// Taken before a transport starts and kept until it ends.
#[cfg(not(windows))]
pub async fn admit_session() -> hbb_common::ResultType<Option<ConnectionLease>> {
    Ok(None)
}

#[cfg(windows)]
mod win {
    use crate::raatik::{
        update_platform::{self as platform, FileIdentity},
        updates::UpdateError,
    };
    use hbb_common::{bail, log, tokio, ResultType};
    use std::{
        fs::{File, OpenOptions},
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        path::{Path, PathBuf},
        time::Duration,
    };
    use windows::Win32::{
        Foundation::{ERROR_LOCK_VIOLATION, HANDLE},
        Storage::FileSystem::{
            LockFileEx, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_SHARE_READ,
            FILE_SHARE_WRITE, LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LOCK_FILE_FLAGS,
        },
        System::IO::OVERLAPPED,
    };

    /// Run by the installer from the program it has just copied.
    pub const CREATE_ARG: &str = "--raatik-create-gate";
    pub const GATE_FILE: &str = ".raatik-update-gate.lock";
    // SYSTEM and Administrators own it; users can read and lock it, never write or delete it.
    const GATE_SDDL: &str = "D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;BU)";

    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_PATH_NOT_FOUND: i32 = 3;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;

    // The UI looks at the gate by locking it for an instant (`preflight`). A session starting in
    // that instant waits it out instead of being turned away.
    const ADMISSION_ATTEMPTS: u32 = 5;
    const ADMISSION_PAUSE: Duration = Duration::from_millis(200);

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum UpdateScope {
        Installed { install_dir: PathBuf },
    }

    impl UpdateScope {
        /// `None` for a process that is not the installed one: it takes no lease.
        pub fn current() -> Option<Self> {
            if !crate::platform::is_installed() || !crate::platform::is_running_from_installed_exe()
            {
                return None;
            }
            let install_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
            Some(Self::Installed { install_dir })
        }

        pub fn install_dir(&self) -> &Path {
            let Self::Installed { install_dir } = self;
            install_dir
        }

        fn gate(&self) -> PathBuf {
            self.install_dir().join(GATE_FILE)
        }
    }

    /// Held by one session's transport. Dropping it closes the handle, and with it the lock.
    #[derive(Debug)]
    pub struct ConnectionLease {
        _gate: File,
    }

    /// Held by the elevated worker for its whole transaction.
    #[derive(Debug)]
    pub struct InstallLease {
        _gate: File,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum GateFault {
        Missing,
        /// Not the file the installer made. Installation refuses it for the same reason.
        Invalid,
        /// Another program has it open without sharing, for now.
        InUse,
        Conflict,
        Other,
    }

    /// Creates the gate, or repairs its permissions. Elevated installer only.
    pub fn create_gate(install_dir: &Path) -> ResultType<()> {
        let path = install_dir.join(GATE_FILE);
        if std::fs::symlink_metadata(&path).is_ok() {
            if open_gate(&path).is_ok() {
                return Ok(());
            }
            std::fs::remove_file(&path)?;
        }
        platform::create_protected_file(&path, GATE_SDDL)?;
        if let Err(fault) = open_gate(&path) {
            bail!("the update gate is not usable after its creation: {fault:?}");
        }
        Ok(())
    }

    /// `--raatik-create-gate`. The installation goes on without a gate: only updates need it.
    pub fn create_for_installer() {
        let create = || -> ResultType<()> {
            if !crate::platform::is_elevated(None).unwrap_or(false) {
                bail!("not elevated");
            }
            let exe = std::env::current_exe()?;
            let install_dir = exe.parent().unwrap_or(&exe);
            super::super::update_install::forget_attempts(install_dir);
            create_gate(install_dir)
        };
        if let Err(err) = create() {
            log::error!("cannot create the update gate: {err}");
        }
    }

    fn open_gate(path: &Path) -> Result<File, GateFault> {
        // No FILE_SHARE_DELETE: a locked gate cannot be renamed away and replaced.
        let file = OpenOptions::new()
            .access_mode(FILE_GENERIC_READ.0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
            .map_err(|err| match err.raw_os_error() {
                Some(ERROR_FILE_NOT_FOUND) | Some(ERROR_PATH_NOT_FOUND) => GateFault::Missing,
                // Its permissions are not the installer's, so `validate` stops the worker too.
                Some(ERROR_ACCESS_DENIED) => GateFault::Invalid,
                Some(ERROR_SHARING_VIOLATION) => GateFault::InUse,
                _ => {
                    log::warn!("cannot open the update gate: {err}");
                    GateFault::Other
                }
            })?;
        validate(&file, path).map_err(|err| {
            log::warn!("the update gate is not valid: {err}");
            GateFault::Invalid
        })?;
        Ok(file)
    }

    fn validate(file: &File, path: &Path) -> ResultType<()> {
        let identity = FileIdentity::of(file)?;
        if identity.is_reparse_point || identity.is_directory {
            bail!("not a regular file");
        }
        // The handle must lead to the file named by the canonical folder, not through a link.
        let folder = path.parent().unwrap_or(path).canonicalize()?;
        if !platform::same_path(&identity.path, &folder.join(GATE_FILE)) {
            bail!("reached through a link");
        }
        if !platform::is_trusted_owner(&identity.owner) {
            bail!("owned by {}", identity.owner);
        }
        // Compared as Windows writes it back, so any added or removed right shows. It grants
        // users read access, hence a session that cannot open the gate while the worker can is
        // not possible for a gate that passes here.
        let expected = platform::normalized_dacl(GATE_SDDL)?;
        if identity.dacl != expected {
            bail!("unexpected permissions");
        }
        Ok(())
    }

    fn lock(file: &File, exclusive: bool) -> Result<(), GateFault> {
        let mut flags: LOCK_FILE_FLAGS = LOCKFILE_FAIL_IMMEDIATELY;
        if exclusive {
            flags |= LOCKFILE_EXCLUSIVE_LOCK;
        }
        let mut overlapped = OVERLAPPED::default();
        unsafe {
            LockFileEx(
                HANDLE(file.as_raw_handle()),
                flags,
                None,
                1,
                0,
                &mut overlapped,
            )
        }
        .map_err(|err| {
            if err.code() == ERROR_LOCK_VIOLATION.to_hresult() {
                GateFault::Conflict
            } else {
                log::warn!("cannot lock the update gate: {err}");
                GateFault::Other
            }
        })
    }

    fn take(scope: &UpdateScope, exclusive: bool) -> Result<File, GateFault> {
        let file = open_gate(&scope.gate())?;
        lock(&file, exclusive)?;
        Ok(file)
    }

    /// `Busy`: try again soon. `StateUnknown`: there is no usable gate, and no update either.
    pub fn acquire_connection_lease(scope: &UpdateScope) -> Result<ConnectionLease, UpdateError> {
        match take(scope, false) {
            Ok(gate) => Ok(ConnectionLease { _gate: gate }),
            Err(GateFault::Conflict | GateFault::InUse) => Err(UpdateError::Busy),
            Err(_) => Err(UpdateError::StateUnknown),
        }
    }

    pub fn try_acquire_install_lease(scope: &UpdateScope) -> Result<InstallLease, UpdateError> {
        match take(scope, true) {
            Ok(gate) => Ok(InstallLease { _gate: gate }),
            Err(GateFault::Conflict) => Err(UpdateError::ActiveConnections),
            Err(_) => Err(UpdateError::StateUnknown),
        }
    }

    /// Taken before a transport starts and kept until it ends. An update being installed
    /// refuses the session; so does a gate that another program holds open for the moment, since
    /// the worker could lock it right after. A missing or damaged gate must never stop remote support: the
    /// session goes on without a lease, and the worker refuses to install over the same gate.
    pub async fn admit_session() -> ResultType<Option<ConnectionLease>> {
        match UpdateScope::current() {
            Some(scope) => admit_session_in(&scope).await,
            None => Ok(None),
        }
    }

    pub(in crate::raatik) async fn admit_session_in(
        scope: &UpdateScope,
    ) -> ResultType<Option<ConnectionLease>> {
        let mut attempt = 1;
        loop {
            match acquire_connection_lease(scope) {
                Ok(lease) => return Ok(Some(lease)),
                Err(UpdateError::Busy) if attempt < ADMISSION_ATTEMPTS => {
                    attempt += 1;
                    tokio::time::sleep(ADMISSION_PAUSE).await;
                }
                Err(UpdateError::Busy) => bail!(super::UPDATE_IN_PROGRESS),
                Err(_) => {
                    log::warn!("no usable update gate: session not tracked, updates are refused");
                    return Ok(None);
                }
            }
        }
    }
}
