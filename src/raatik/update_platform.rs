//! The Windows calls behind the update: protected files, processes, the service and the pipe.
//! No decision of the update is taken here; see `update_install`.

use hbb_common::{
    anyhow::anyhow,
    bail, log,
    tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::windows::named_pipe::{
            ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
        },
        runtime::Runtime,
        time::timeout_at,
    },
    ResultType,
};
use serde_derive::{Deserialize, Serialize};
use std::{
    ffi::{c_void, OsStr, OsString},
    fs::{File, OpenOptions},
    io, mem,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows::{
    core::{w, Owned, BOOL, PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            LocalFree, ERROR_CANCELLED, ERROR_SERVICE_DOES_NOT_EXIST, FILETIME, HANDLE, HLOCAL,
            HWND, LPARAM, LUID, WAIT_OBJECT_0, WPARAM,
        },
        Security::{
            AdjustTokenPrivileges,
            Authorization::{
                ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
                ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
                SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            DuplicateTokenEx, GetTokenInformation, LookupPrivilegeValueW, SecurityImpersonation,
            SetFileSecurityW, TokenPrimary, TokenUser, DACL_SECURITY_INFORMATION,
            OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
            PSID, SECURITY_ATTRIBUTES, SE_DEBUG_NAME, SE_PRIVILEGE_ENABLED, TOKEN_ACCESS_MASK,
            TOKEN_ADJUST_PRIVILEGES, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_IMPERSONATE,
            TOKEN_PRIVILEGES, TOKEN_QUERY, TOKEN_USER,
        },
        Storage::FileSystem::{
            CreateDirectoryW, CreateFileW, GetFileInformationByHandle, GetFileVersionInfoSizeW,
            GetFileVersionInfoW, GetFinalPathNameByHandleW, MoveFileExW, VerQueryValueW,
            BY_HANDLE_FILE_INFORMATION, CREATE_NEW, FILE_ATTRIBUTE_DIRECTORY,
            FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
            FILE_SHARE_WRITE, GETFINALPATHNAMEBYHANDLE_FLAGS, MOVEFILE_REPLACE_EXISTING,
            MOVEFILE_WRITE_THROUGH, VS_FIXEDFILEINFO,
        },
        System::{
            Com::{
                CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
                COINIT_DISABLE_OLE1DDE,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId},
            Threading::{
                CreateProcessWithTokenW, GetCurrentProcess, GetProcessId, GetProcessTimes,
                OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, TerminateProcess,
                WaitForSingleObject, CREATE_PROCESS_LOGON_FLAGS, CREATE_UNICODE_ENVIRONMENT,
                PROCESS_ACCESS_RIGHTS, PROCESS_INFORMATION, PROCESS_NAME_FORMAT,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
                STARTUPINFOW,
            },
        },
        UI::{
            Shell::{
                FOLDERID_RoamingAppData, SHGetKnownFolderPath, ShellExecuteExW, KF_FLAG_DEFAULT,
                SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, PostMessageW, SW_HIDE, WM_CLOSE,
            },
        },
    },
};
use windows_service::{
    service::{
        Service, ServiceAccess, ServiceErrorControl, ServiceInfo, ServiceStartType, ServiceState,
        ServiceType,
    },
    service_manager::{ServiceManager, ServiceManagerAccess},
};

const SID_SYSTEM: &str = "S-1-5-18";
const SID_ADMINISTRATORS: &str = "S-1-5-32-544";
pub const MAX_PIPE_MESSAGE: usize = 4096;
const SERVICE_POLL: Duration = Duration::from_millis(200);

pub fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

// ---------------------------------------------------------------- files and permissions

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn from_sddl(sddl: &str) -> ResultType<Self> {
        let sddl = wide(OsStr::new(sddl));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }?;
        Ok(Self(descriptor))
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0 .0,
            bInheritHandle: false.into(),
        }
    }

    fn dacl(&self) -> ResultType<Dacl> {
        let mut text = PWSTR::null();
        unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                self.0,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                None,
            )
        }?;
        let value = unsafe { text.to_string() };
        unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
        Ok(Dacl::parse(&value?))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0 .0))) };
    }
}

/// The access rules of a DACL, without the bookkeeping flags Windows adds on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dacl {
    protected: bool,
    rules: String,
}

impl Dacl {
    fn parse(sddl: &str) -> Self {
        let sddl = sddl.strip_prefix("D:").unwrap_or(sddl);
        let (flags, rules) = sddl.split_at(sddl.find('(').unwrap_or(sddl.len()));
        Self {
            protected: flags.contains('P'),
            rules: rules.to_owned(),
        }
    }
}

pub fn normalized_dacl(sddl: &str) -> ResultType<Dacl> {
    Descriptor::from_sddl(sddl)?.dacl()
}

/// What an elevated process creates belongs to the administrators, not to the user behind it,
/// whose ownership would let any of their programs change the permissions.
fn owned(sddl: &str) -> ResultType<Descriptor> {
    if crate::platform::is_elevated(None).unwrap_or(false) {
        Descriptor::from_sddl(&format!("O:BA{sddl}"))
    } else {
        Descriptor::from_sddl(sddl)
    }
}

pub fn create_protected_file(path: &Path, sddl: &str) -> ResultType<File> {
    let descriptor = owned(sddl)?;
    let name = wide(path.as_os_str());
    let handle = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            Some(&descriptor.attributes()),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
    }?;
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

/// Fails when the folder exists, so its permissions are never someone else's.
pub fn create_protected_dir(path: &Path, sddl: &str) -> ResultType<()> {
    let descriptor = owned(sddl)?;
    let name = wide(path.as_os_str());
    unsafe { CreateDirectoryW(PCWSTR(name.as_ptr()), Some(&descriptor.attributes())) }?;
    Ok(())
}

pub fn protect_dir(path: &Path, sddl: &str) -> ResultType<()> {
    let descriptor = Descriptor::from_sddl(sddl)?;
    let name = wide(path.as_os_str());
    unsafe {
        SetFileSecurityW(
            PCWSTR(name.as_ptr()),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            descriptor.0,
        )
    }
    .ok()?;
    Ok(())
}

/// Tries again, for `limit`, while another program has the file open: a virus scanner or an
/// indexer looks at every new file for a moment. Any other error ends it at once.
pub fn retry_in_use<T>(limit: Duration, mut work: impl FnMut() -> ResultType<T>) -> ResultType<T> {
    const PAUSE: Duration = Duration::from_millis(100);
    let deadline = Instant::now() + limit;
    loop {
        match work() {
            Err(err) if is_in_use(&err) && Instant::now() < deadline => std::thread::sleep(PAUSE),
            result => return result,
        }
    }
}

fn is_in_use(err: &hbb_common::anyhow::Error) -> bool {
    // Access denied, sharing violation, lock violation.
    err.downcast_ref::<io::Error>()
        .and_then(io::Error::raw_os_error)
        .is_some_and(|code| matches!(code, 5 | 32 | 33))
}

/// A rename that is on the disk when it returns.
pub fn rename_durably(from: &Path, to: &Path, replace: bool, limit: Duration) -> ResultType<()> {
    let (from, to) = (wide(from.as_os_str()), wide(to.as_os_str()));
    let mut flags = MOVEFILE_WRITE_THROUGH;
    if replace {
        flags |= MOVEFILE_REPLACE_EXISTING;
    }
    retry_in_use(limit, || {
        unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), flags) }
            // The Win32 code, as `io::Error` has it, is the low half of the HRESULT.
            .map_err(|err| io::Error::from_raw_os_error(err.code().0 & 0xffff))?;
        Ok(())
    })
}

pub fn is_reparse_point(path: &Path) -> io::Result<bool> {
    use std::os::windows::fs::MetadataExt;
    Ok(std::fs::symlink_metadata(path)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0)
}

/// Opens a folder so that neither it nor a folder above it can be renamed or deleted.
pub fn pin_dir(path: &Path) -> ResultType<File> {
    let folder = OpenOptions::new()
        .access_mode(FILE_GENERIC_READ.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)?;
    let identity = FileIdentity::of(&folder)?;
    if identity.is_reparse_point || !identity.is_directory {
        bail!("not a regular folder: {}", path.display());
    }
    Ok(folder)
}

/// Opens a regular file for reading. While the handle lives nobody can write, rename or delete
/// the file, so what was checked is what is used.
pub fn open_locked(path: &Path) -> ResultType<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let identity = FileIdentity::of(&file)?;
    if identity.is_reparse_point || identity.is_directory {
        bail!("not a regular file: {}", path.display());
    }
    Ok(file)
}

pub struct FileIdentity {
    pub path: PathBuf,
    pub is_directory: bool,
    pub is_reparse_point: bool,
    pub owner: String,
    pub dacl: Dacl,
}

impl FileIdentity {
    pub fn of(file: &File) -> ResultType<Self> {
        let handle = HANDLE(file.as_raw_handle());
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(handle, &mut info) }?;
        let mut buffer = vec![0u16; 32 * 1024];
        let length = unsafe {
            GetFinalPathNameByHandleW(handle, &mut buffer, GETFINALPATHNAMEBYHANDLE_FLAGS(0))
        } as usize;
        if length == 0 || length >= buffer.len() {
            return Err(io::Error::last_os_error().into());
        }
        let mut owner = PSID::default();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                Some(&mut owner),
                None,
                None,
                None,
                Some(&mut descriptor),
            )
        }
        .ok()?;
        let descriptor = Descriptor(descriptor);
        Ok(Self {
            path: PathBuf::from(OsString::from_wide(&buffer[..length])),
            is_directory: info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
            is_reparse_point: info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0,
            owner: sid_to_string(owner)?,
            dacl: descriptor.dacl()?,
        })
    }
}

fn sid_to_string(sid: PSID) -> ResultType<String> {
    let mut text = PWSTR::null();
    unsafe { ConvertSidToStringSidW(sid, &mut text) }?;
    let value = unsafe { text.to_string() };
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    Ok(value?)
}

pub fn is_trusted_owner(sid: &str) -> bool {
    // An unelevated test process can only create files of its own user.
    #[cfg(test)]
    if crate::platform::windows::current_process_user_sid_string().is_ok_and(|user| user == sid) {
        return true;
    }
    sid == SID_SYSTEM || sid == SID_ADMINISTRATORS
}

fn plain_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    match text.strip_prefix(r"\\?\unc\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    }
}

/// Compares full Windows paths as text: no case, no `\\?\`.
pub fn same_path(a: &Path, b: &Path) -> bool {
    plain_path(a) == plain_path(b)
}

pub fn is_inside(path: &Path, folder: &Path) -> bool {
    let folder = plain_path(folder);
    plain_path(path)
        .strip_prefix(folder.trim_end_matches('\\'))
        .is_some_and(|rest| rest.starts_with('\\'))
}

// ---------------------------------------------------------------- the packed executable

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExeIdentity {
    pub machine: u16,
    pub product_name: String,
    pub product_version: String,
    pub file_version: (u32, u32, u32),
}

pub fn exe_identity(path: &Path) -> ResultType<ExeIdentity> {
    let machine = pe_machine(&std::fs::read(path)?)
        .ok_or_else(|| anyhow!("not a Windows program: {}", path.display()))?;
    let name = wide(path.as_os_str());
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(name.as_ptr()), None) };
    if size == 0 {
        bail!("no version information in {}", path.display());
    }
    let mut block = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(PCWSTR(name.as_ptr()), None, size, block.as_mut_ptr().cast()) }?;
    let (fixed, length) = query_version(&block, "\\")?;
    if (length as usize) < mem::size_of::<VS_FIXEDFILEINFO>() {
        bail!("short version information in {}", path.display());
    }
    let fixed = unsafe { std::ptr::read_unaligned(fixed.cast::<VS_FIXEDFILEINFO>()) };
    let (translation, length) = query_version(&block, "\\VarFileInfo\\Translation")?;
    if length < 4 {
        bail!(
            "no language in the version information of {}",
            path.display()
        );
    }
    let translation = unsafe { std::ptr::read_unaligned(translation.cast::<[u16; 2]>()) };
    let text = |key: &str| -> ResultType<String> {
        let (value, length) = query_version(
            &block,
            &format!(
                "\\StringFileInfo\\{:04x}{:04x}\\{key}",
                translation[0], translation[1]
            ),
        )?;
        let value = unsafe { std::slice::from_raw_parts(value.cast::<u16>(), length as usize) };
        Ok(String::from_utf16_lossy(value)
            .trim_end_matches('\0')
            .to_owned())
    };
    Ok(ExeIdentity {
        machine,
        product_name: text("ProductName")?,
        product_version: text("ProductVersion")?,
        file_version: (
            fixed.dwFileVersionMS >> 16,
            fixed.dwFileVersionMS & 0xffff,
            fixed.dwFileVersionLS >> 16,
        ),
    })
}

fn query_version(block: &[u8], key: &str) -> ResultType<(*const c_void, u32)> {
    let key_wide = wide(OsStr::new(key));
    let mut value = null_mut();
    let mut length = 0;
    let found = unsafe {
        VerQueryValueW(
            block.as_ptr().cast(),
            PCWSTR(key_wide.as_ptr()),
            &mut value,
            &mut length,
        )
    };
    if !found.as_bool() || value.is_null() {
        bail!("no {key} in the version information");
    }
    Ok((value, length))
}

fn pe_machine(image: &[u8]) -> Option<u16> {
    if image.get(..2)? != b"MZ" {
        return None;
    }
    let header = u32::from_le_bytes(image.get(0x3c..0x40)?.try_into().ok()?) as usize;
    if image.get(header..header.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let machine = image.get(header + 4..header + 6)?;
    Some(u16::from_le_bytes(machine.try_into().ok()?))
}

// ---------------------------------------------------------------- processes

/// A process found once and kept by handle, so its id cannot be reused underneath.
pub struct Process {
    handle: Owned<HANDLE>,
    pub pid: u32,
}

impl Process {
    pub fn open(pid: u32) -> ResultType<Self> {
        Self::open_with(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE)
    }

    fn open_with(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> ResultType<Self> {
        let handle = unsafe { OpenProcess(access, false, pid) }?;
        Self::from_handle(handle)
    }

    fn from_handle(handle: HANDLE) -> ResultType<Self> {
        let handle = unsafe { Owned::new(handle) };
        let pid = unsafe { GetProcessId(*handle) };
        if pid == 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self { handle, pid })
    }

    /// Asked only where it is needed: a handle that Windows gave may not allow it.
    pub fn created(&self) -> ResultType<u64> {
        creation_time(*self.handle)
    }

    pub fn image_path(&self) -> ResultType<PathBuf> {
        let mut buffer = vec![0u16; 32 * 1024];
        let mut length = buffer.len() as u32;
        unsafe {
            QueryFullProcessImageNameW(
                *self.handle,
                PROCESS_NAME_FORMAT(0),
                PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )
        }?;
        Ok(PathBuf::from(OsString::from_wide(
            &buffer[..length as usize],
        )))
    }

    /// `true` once the process has ended.
    pub fn wait(&self, limit: Duration) -> bool {
        let limit = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
        unsafe { WaitForSingleObject(*self.handle, limit) == WAIT_OBJECT_0 }
    }

    pub fn terminate(&self) -> ResultType<()> {
        unsafe { TerminateProcess(*self.handle, 1) }?;
        Ok(())
    }
}

fn creation_time(process: HANDLE) -> ResultType<u64> {
    let mut created = FILETIME::default();
    let (mut exited, mut kernel, mut user) = Default::default();
    unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }?;
    Ok(((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64)
}

pub fn current_process_creation_time() -> ResultType<u64> {
    creation_time(unsafe { GetCurrentProcess() })
}

/// The ids of every process and of the one that started it.
fn all_processes() -> ResultType<Vec<(u32, u32)>> {
    let snapshot = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?) };
    let mut entry = PROCESSENTRY32W {
        dwSize: mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    let mut more = unsafe { Process32FirstW(*snapshot, &mut entry) };
    while more.is_ok() {
        found.push((entry.th32ProcessID, entry.th32ParentProcessID));
        more = unsafe { Process32NextW(*snapshot, &mut entry) };
    }
    Ok(found)
}

/// The processes that `parent` started and that run `exe`.
pub fn children_of(parent: u32, exe: &Path) -> ResultType<Vec<u32>> {
    // Windows names the real file, while the installation can be reached through a junction.
    let exe = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
    let runs_exe = |pid: u32| -> bool {
        Process::open(pid)
            .and_then(|process| process.image_path())
            .is_ok_and(|image| same_path(&image, &exe))
    };
    Ok(all_processes()?
        .into_iter()
        .filter(|(pid, started_by)| *started_by == parent && runs_exe(*pid))
        .map(|(pid, _)| pid)
        .collect())
}

/// Every process whose program is accepted, except this one.
pub fn processes_of(accept: impl Fn(&Path) -> bool) -> ResultType<Vec<Process>> {
    let mut found = Vec::new();
    for (pid, _) in all_processes()? {
        if pid != 0 && pid != std::process::id() {
            let process = Process::open_with(
                pid,
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE,
            );
            // Protected system processes cannot be opened; none of them is ours.
            if let Ok(process) = process {
                if process.image_path().is_ok_and(|image| accept(&image)) {
                    found.push(process);
                }
            }
        }
    }
    Ok(found)
}

/// Asks every window of the processes to close.
pub fn post_close(processes: &[Process]) {
    unsafe extern "system" fn close(window: HWND, pids: LPARAM) -> BOOL {
        let pids = &*(pids.0 as *const Vec<u32>);
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pids.contains(&pid) {
            let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        true.into()
    }
    let pids: Vec<u32> = processes.iter().map(|process| process.pid).collect();
    if let Err(err) = unsafe { EnumWindows(Some(close), LPARAM(&pids as *const _ as isize)) } {
        log::warn!("cannot list the windows to close: {err}");
    }
}

/// The user's process that asked for the update. Its token leads to the user's own folder and
/// later starts the new version as that user, not elevated.
pub struct Initiator {
    pub process: Process,
    token: Owned<HANDLE>,
    pub sid: String,
}

impl Initiator {
    pub fn open(pid: u32, created: u64, expected_exe: &Path) -> ResultType<Self> {
        // Needed when another administrator account approved the elevation.
        if let Err(err) = enable_debug_privilege() {
            log::warn!("no debug privilege: {err}");
        }
        let process = Process::open(pid)?;
        if process.created()? != created {
            bail!("the process that asked for the update has ended");
        }
        let image = process.image_path()?.canonicalize()?;
        if !same_path(&image, &expected_exe.canonicalize()?) {
            bail!("the update was not asked for by the installed program");
        }
        let mut token = HANDLE::default();
        unsafe {
            OpenProcessToken(
                *process.handle,
                TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_IMPERSONATE | TOKEN_ASSIGN_PRIMARY,
                &mut token,
            )
        }?;
        let token = unsafe { Owned::new(token) };
        let sid = token_user(*token)?;
        Ok(Self {
            process,
            token,
            sid,
        })
    }

    pub fn roaming_folder(&self) -> ResultType<PathBuf> {
        let value = unsafe {
            SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, Some(*self.token))
        }?;
        let path = unsafe { value.to_hstring() };
        unsafe { CoTaskMemFree(Some(value.0.cast())) };
        Ok(PathBuf::from(path.to_os_string()))
    }

    pub fn launch(&self, exe: &Path, arguments: &str) -> ResultType<Process> {
        let mut token = HANDLE::default();
        unsafe {
            DuplicateTokenEx(
                *self.token,
                TOKEN_ACCESS_MASK(0x0200_0000), // MAXIMUM_ALLOWED
                None,
                SecurityImpersonation,
                TokenPrimary,
                &mut token,
            )
        }?;
        let token = unsafe { Owned::new(token) };
        let mut environment = null_mut();
        unsafe { CreateEnvironmentBlock(&mut environment, Some(*token), false) }?;
        let application = wide(exe.as_os_str());
        let mut command = wide(OsStr::new(&format!("\"{}\" {arguments}", exe.display())));
        let folder = wide(exe.parent().unwrap_or(exe).as_os_str());
        let mut desktop = wide(OsStr::new("winsta0\\default"));
        let startup = STARTUPINFOW {
            cb: mem::size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desktop.as_mut_ptr()),
            ..Default::default()
        };
        let mut started = PROCESS_INFORMATION::default();
        let result = unsafe {
            CreateProcessWithTokenW(
                *token,
                CREATE_PROCESS_LOGON_FLAGS(0),
                PCWSTR(application.as_ptr()),
                Some(PWSTR(command.as_mut_ptr())),
                CREATE_UNICODE_ENVIRONMENT,
                Some(environment),
                PCWSTR(folder.as_ptr()),
                &startup,
                &mut started,
            )
        };
        unsafe {
            let _ = DestroyEnvironmentBlock(environment);
        }
        result?;
        let _thread = unsafe { Owned::new(started.hThread) };
        Process::from_handle(started.hProcess)
    }
}

fn token_user(token: HANDLE) -> ResultType<String> {
    let mut length = 0;
    unsafe {
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut length);
    }
    // u64 keeps the structure aligned.
    let mut buffer = vec![0u64; (length as usize + 7) / 8];
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            (buffer.len() * 8) as u32,
            &mut length,
        )?;
        sid_to_string((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

fn enable_debug_privilege() -> ResultType<()> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
    }?;
    let token = unsafe { Owned::new(token) };
    let mut luid = LUID::default();
    unsafe { LookupPrivilegeValueW(None, SE_DEBUG_NAME, &mut luid) }?;
    let mut privileges = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        ..Default::default()
    };
    privileges.Privileges[0].Luid = luid;
    privileges.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
    unsafe { AdjustTokenPrivileges(*token, false, Some(&privileges), 0, None, None) }?;
    Ok(())
}

pub enum Elevation {
    Started(Process),
    Denied,
}

/// Asks Windows to run the installed program elevated. The user sees one prompt.
pub fn launch_elevated(exe: &Path, arguments: &str) -> ResultType<Elevation> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let file = wide(exe.as_os_str());
    let arguments = wide(OsStr::new(arguments));
    let folder = wide(exe.parent().unwrap_or(exe).as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let result = unsafe { ShellExecuteExW(&mut info) };
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    match result {
        Ok(()) if !info.hProcess.is_invalid() && !info.hProcess.0.is_null() => {
            Ok(Elevation::Started(Process::from_handle(info.hProcess)?))
        }
        Ok(()) => bail!("Windows returned no process for the update worker"),
        Err(err) if err.code() == ERROR_CANCELLED.to_hresult() => Ok(Elevation::Denied),
        Err(err) => Err(err.into()),
    }
}

// ---------------------------------------------------------------- the service

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServicePresence {
    NotRegistered,
    Stopped,
    /// Running, starting or stopping.
    Active,
}

fn open_service(name: &str, access: ServiceAccess) -> ResultType<Option<Service>> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    match manager.open_service(name, access) {
        Ok(service) => Ok(Some(service)),
        Err(windows_service::Error::Winapi(err))
            if err.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST.0 as i32) =>
        {
            Ok(None)
        }
        Err(err) => Err(err.into()),
    }
}

pub fn service_presence(name: &str) -> ResultType<ServicePresence> {
    let Some(service) = open_service(name, ServiceAccess::QUERY_STATUS)? else {
        return Ok(ServicePresence::NotRegistered);
    };
    Ok(match service.query_status()?.current_state {
        ServiceState::Stopped => ServicePresence::Stopped,
        _ => ServicePresence::Active,
    })
}

pub fn stop_service(name: &str, limit: Duration, again: Duration) -> ResultType<()> {
    let Some(service) = open_service(name, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP)?
    else {
        return Ok(());
    };
    until_stopped(
        limit,
        again,
        || Ok(service.query_status()?.current_state),
        || {
            service.stop()?;
            Ok(())
        },
    )
}

/// Registers the service when it is missing, starts it and waits until it runs.
pub fn run_service(name: &str, exe: &Path, limit: Duration) -> ResultType<()> {
    let access = ServiceAccess::QUERY_STATUS | ServiceAccess::START;
    let service = match open_service(name, access)? {
        Some(service) => service,
        None => {
            let manager = ServiceManager::local_computer(
                None::<&str>,
                ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
            )?;
            // The same registration as `get_create_service` in src/platform/windows.rs.
            manager.create_service(
                &ServiceInfo {
                    name: OsString::from(name),
                    display_name: OsString::from(format!("{name} Service")),
                    service_type: ServiceType::OWN_PROCESS,
                    start_type: ServiceStartType::AutoStart,
                    error_control: ServiceErrorControl::Normal,
                    executable_path: exe.to_path_buf(),
                    launch_arguments: vec![OsString::from("--service")],
                    dependencies: vec![],
                    account_name: None,
                    account_password: None,
                },
                access,
            )?
        }
    };
    let deadline = Instant::now() + limit;
    let mut asked = false;
    loop {
        match service.query_status()?.current_state {
            ServiceState::Running => return Ok(()),
            ServiceState::Stopped if asked => bail!("the service stopped right after its start"),
            ServiceState::Stopped => {
                service.start::<&str>(&[])?;
                asked = true;
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            bail!("the service did not start in time");
        }
        std::thread::sleep(SERVICE_POLL);
    }
}

/// The service loses a request that comes before its own listener is open, which can be after it
/// reported `Running`. So it is asked every `again` while it goes on.
pub fn until_stopped(
    limit: Duration,
    again: Duration,
    mut state: impl FnMut() -> ResultType<ServiceState>,
    mut stop: impl FnMut() -> ResultType<()>,
) -> ResultType<()> {
    let deadline = Instant::now() + limit;
    let mut asked: Option<Instant> = None;
    loop {
        match state()? {
            ServiceState::Stopped => return Ok(()),
            // A starting service takes no stop request yet.
            ServiceState::Running | ServiceState::Paused
                if !asked.is_some_and(|at| at.elapsed() < again) =>
            {
                // It may have ended by itself in between; the state decides.
                if let Err(err) = stop() {
                    log::warn!("the service took no stop request: {err}");
                }
                asked = Some(Instant::now());
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            bail!("the service did not stop in time");
        }
        std::thread::sleep(SERVICE_POLL);
    }
}

/// Succeeds once the service runs with one and the same server process for `settle`. `service`
/// gives the id of the running service, `server` that of the server it started.
pub fn until_confirmed(
    limit: Duration,
    settle: Duration,
    mut service: impl FnMut() -> ResultType<Option<u32>>,
    mut server: impl FnMut(u32) -> ResultType<Option<u32>>,
) -> ResultType<()> {
    let deadline = Instant::now() + limit;
    let mut seen: Option<((u32, u32), Instant)> = None;
    loop {
        let Some(service) = service()? else {
            bail!("the service does not run any more");
        };
        // The service reports `Running` before it starts the server.
        match server(service)?.map(|server| (service, server)) {
            Some(pair) => match seen {
                Some((before, since)) if before == pair => {
                    if since.elapsed() >= settle {
                        return Ok(());
                    }
                }
                _ => seen = Some((pair, Instant::now())),
            },
            None => seen = None,
        }
        if Instant::now() >= deadline {
            bail!("the service has no lasting server process");
        }
        std::thread::sleep(SERVICE_POLL);
    }
}

pub fn confirm_service(
    name: &str,
    exe: &Path,
    limit: Duration,
    settle: Duration,
) -> ResultType<()> {
    let service = open_service(name, ServiceAccess::QUERY_STATUS)?
        .ok_or_else(|| anyhow!("the service is not registered"))?;
    until_confirmed(
        limit,
        settle,
        || {
            let status = service.query_status()?;
            Ok(status
                .process_id
                .filter(|_| status.current_state == ServiceState::Running))
        },
        // The first of them in the order of Windows; the service keeps only one.
        |service| Ok(children_of(service, exe)?.first().copied()),
    )
}

fn start_type(name: &str) -> ResultType<Option<ServiceStartType>> {
    Ok(match open_service(name, ServiceAccess::QUERY_CONFIG)? {
        Some(service) => Some(service.query_config()?.start_type),
        None => None,
    })
}

/// Everything that is stopped has to start again, and the window comes back only with the help
/// of Windows' Secondary Logon service.
pub fn check_services(name: &str) -> ResultType<()> {
    check_start_types(start_type(name)?, start_type("seclogon")?)
}

/// `None`: not registered.
pub fn check_start_types(
    service: Option<ServiceStartType>,
    secondary_logon: Option<ServiceStartType>,
) -> ResultType<()> {
    if service == Some(ServiceStartType::Disabled) {
        bail!("the service is disabled and could not be started again");
    }
    if matches!(secondary_logon, None | Some(ServiceStartType::Disabled)) {
        bail!("Windows' Secondary Logon service is disabled");
    }
    Ok(())
}

// ---------------------------------------------------------------- the pipe

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipeMessage {
    pub request_id: String,
    pub stage: String,
    pub code: Option<String>,
    pub version: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PipeRead {
    Message(PipeMessage),
    /// Nothing complete arrived in time; reading can go on.
    Timeout,
    Closed,
}

pub fn pipe_name(request: &str) -> String {
    format!(r"\\.\pipe\RaatikDesk.Update.{request}")
}

fn pipe_runtime() -> io::Result<Runtime> {
    hbb_common::tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}

/// The waiting end. It talks only to the one process it was told to expect. Blocking: use it
/// on a thread of its own, never inside a runtime.
pub struct PipeServer {
    runtime: Runtime,
    pipe: NamedPipeServer,
    received: Vec<u8>,
}

impl PipeServer {
    /// `user`: the SID of the interactive user, besides SYSTEM and the administrators.
    pub fn create(name: &str, user: &str) -> ResultType<Self> {
        let runtime = pipe_runtime()?;
        let descriptor = Descriptor::from_sddl(&format!(
            "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;{user})S:(ML;;NW;;;ME)"
        ))?;
        let mut attributes = descriptor.attributes();
        let pipe = {
            let _entered = runtime.enter();
            unsafe {
                ServerOptions::new()
                    .first_pipe_instance(true)
                    .reject_remote_clients(true)
                    .max_instances(1)
                    .create_with_security_attributes_raw(
                        name,
                        &mut attributes as *mut _ as *mut c_void,
                    )
            }?
        };
        Ok(Self {
            runtime,
            pipe,
            received: Vec::new(),
        })
    }

    /// Waits for `peer`, as long as it lives. Any other process that connects first is
    /// disconnected.
    pub fn accept(&mut self, peer: &Process, limit: Duration) -> ResultType<()> {
        const SLICE: Duration = Duration::from_millis(500);
        let now = hbb_common::tokio::time::Instant::now;
        let deadline = now() + limit;
        loop {
            // Looked at first: what it did before it ended still counts.
            let ended = peer.wait(Duration::ZERO);
            let slice = deadline.min(now() + SLICE);
            let pipe = &self.pipe;
            // `timeout_at` needs the runtime when it is created, hence the async block.
            let connected = self
                .runtime
                .block_on(async { timeout_at(slice, pipe.connect()).await });
            if connected.is_err() {
                if ended {
                    bail!("the process ended without a word");
                }
                if now() >= deadline {
                    bail!("nobody connected to the update pipe in time");
                }
                continue;
            }
            connected??;
            let mut pid = 0;
            let known = unsafe {
                GetNamedPipeClientProcessId(HANDLE(self.pipe.as_raw_handle()), &mut pid)
            }
            .is_ok()
                // `peer` is an open handle, so its id cannot belong to another process.
                && pid == peer.pid;
            if known {
                return Ok(());
            }
            log::warn!("refused process {pid} on the update pipe");
            self.pipe.disconnect()?;
        }
    }

    pub fn read(&mut self, limit: Duration) -> PipeRead {
        let deadline = hbb_common::tokio::time::Instant::now() + limit;
        loop {
            if let Some(end) = self.received.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.received.drain(..=end).collect();
                match serde_json::from_slice(&line) {
                    Ok(message) => return PipeRead::Message(message),
                    Err(err) => {
                        log::warn!("unreadable message on the update pipe: {err}");
                        return PipeRead::Closed;
                    }
                }
            }
            if self.received.len() >= MAX_PIPE_MESSAGE {
                log::warn!("oversized message on the update pipe");
                return PipeRead::Closed;
            }
            let mut chunk = vec![0u8; MAX_PIPE_MESSAGE - self.received.len()];
            let pipe = &mut self.pipe;
            let read = self
                .runtime
                .block_on(async { timeout_at(deadline, pipe.read(&mut chunk)).await });
            match read {
                Err(_) => return PipeRead::Timeout,
                Ok(Ok(0)) | Ok(Err(_)) => return PipeRead::Closed,
                Ok(Ok(length)) => self.received.extend_from_slice(&chunk[..length]),
            }
        }
    }
}

/// The reporting end. A lost reader never stops the sender.
pub struct PipeClient {
    runtime: Runtime,
    pipe: NamedPipeClient,
}

impl PipeClient {
    /// `server`: the process that must own the pipe, when it is known.
    pub fn connect(name: &str, server: Option<u32>) -> ResultType<Self> {
        let runtime = pipe_runtime()?;
        let pipe = {
            let _entered = runtime.enter();
            // The default options let the server identify this client, never act as it.
            ClientOptions::new().open(name)?
        };
        if let Some(server) = server {
            let mut pid = 0;
            unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid) }?;
            if pid != server {
                bail!("the update pipe belongs to process {pid}");
            }
        }
        Ok(Self { runtime, pipe })
    }

    pub fn send(&mut self, message: &PipeMessage) -> ResultType<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        if line.len() > MAX_PIPE_MESSAGE {
            bail!("message too long for the update pipe");
        }
        let deadline = hbb_common::tokio::time::Instant::now() + Duration::from_secs(2);
        let pipe = &mut self.pipe;
        self.runtime
            .block_on(async { timeout_at(deadline, pipe.write_all(&line)).await })??;
        Ok(())
    }
}
