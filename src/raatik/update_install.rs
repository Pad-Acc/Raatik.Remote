//! Installing a downloaded update (UP-C06).
//!
//! The window of the user starts the *installed* program elevated, as a worker. The worker takes
//! nothing on trust from that window: it asks the server for the release again, copies the
//! download into a folder only administrators can write, checks the copy, unpacks it there and
//! checks every file. Only then, and only while it holds the gate that keeps every session out,
//! does it stop the service and replace the files.
//!
//! `install` is the transaction. Everything it does to the computer apart from the files goes
//! through `Machine`, so its order and every failure are tested on temporary folders.

use super::{
    update_gate::{try_acquire_install_lease, InstallLease, UpdateScope},
    update_platform::{
        self as platform, Elevation, Initiator, PipeClient, PipeMessage, PipeRead, PipeServer,
        Process, ServicePresence,
    },
    updates::{self, Installer, Network, ReleaseMetadata, UpdateError},
};
use crate::ipc::{UpdateProtocolStatus, UpdateSnapshot, RAATIK_UPDATE_PROTOCOL};
use hbb_common::{
    anyhow::anyhow,
    bail,
    chrono::Utc,
    config::{self, Config, Config2},
    log, ResultType,
};
use serde_derive::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use winreg::{
    enums::{RegType, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE},
    types::ToRegValue,
    RegKey, RegValue,
};

pub const APPLY_ARG: &str = "--raatik-apply";
pub const RECOVER_ARG: &str = "--raatik-recover";
pub const READY_PIPE_ARG: &str = "--raatik-ready-pipe";
pub const REQUEST_ARG: &str = "--raatik-request";
pub const RESULT_ARG: &str = "--raatik-update-result";
const EXTRACT_ARG: &str = "--raatik-extract-only";

const STAGES: &str = ".raatik-updates";
const PAYLOAD: &str = "payload";
const BACKUP: &str = "backup";
const ASIDE: &str = "aside";
const FAILED: &str = "failed";
const RECORD: &str = "transaction.json";
const JOURNAL: &str = "journal.log";
const ATTEMPTS: &str = "recovery-attempts";
const MANIFEST: &str = "raatik-payload.json";
const PROGRAM: &str = "RaatikDesk.exe";
const CORE_LIBRARY: &str = "librustdesk.dll";
const NEW_SUFFIX: &str = ".raatik-new";
const PE_X64: u16 = 0x8664;

const STATUS_TIMEOUT_MS: u64 = 2_000;
const EXTRACT_TIMEOUT: Duration = Duration::from_secs(120);
const SERVICE_TIMEOUT: Duration = Duration::from_secs(30);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(15);
const READY_TIMEOUT: Duration = Duration::from_secs(15);
const WORKER_SILENCE: Duration = Duration::from_secs(120);
/// For one file that another program has open.
const IN_USE_LIMIT: Duration = Duration::from_secs(5);
/// For all such waits of one way back together.
const RESTORE_PATIENCE: Duration = Duration::from_secs(60);
const STOP_AGAIN: Duration = Duration::from_secs(3);
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(20);
const CONFIRM_SETTLE: Duration = Duration::from_secs(2);
const PIPE_POLL: Duration = Duration::from_secs(2);
const MAX_RECOVERY_ATTEMPTS: u32 = 3;

// Stages of the messages from the worker to the window.
const STAGE_WORKING: &str = "working";
const STAGE_STOPPING: &str = "stopping";
const STAGE_CLOSING: &str = "closing";
const STAGE_FAILED: &str = "failed";
const STAGE_READY: &str = "ready";

/// SYSTEM and administrators only.
fn stage_sddl() -> String {
    let sddl = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)".to_owned();
    // An unelevated test process has to work in its own stage.
    #[cfg(test)]
    let sddl = format!(
        "{sddl}(A;OICI;FA;;;{})",
        crate::platform::windows::current_process_user_sid_string().unwrap_or_default()
    );
    sddl
}

fn failed(what: &str) -> impl Fn(hbb_common::anyhow::Error) -> UpdateError + '_ {
    move |err| {
        log::error!("update: {what}: {}", updates::redact(&format!("{err:#}")));
        UpdateError::InstallFailed
    }
}

// ---------------------------------------------------------------- the payload

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayloadFile {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PayloadManifest {
    pub schema: u32,
    pub version: String,
    pub files: Vec<PayloadFile>,
}

/// A path inside the installation folder: plain names joined by `/`, nothing Windows reads as
/// another place or another file.
fn is_plain_relative(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|name| {
            !name.is_empty()
                && !name.ends_with(['.', ' '])
                && !name.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                && !name.chars().any(char::is_control)
        })
}

fn hash_file(path: &Path, limit: Duration) -> ResultType<(u64, String)> {
    platform::retry_in_use(limit, || {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        Ok((size, crate::update_hash::sha256_reader_hex(&mut file)?))
    })
}

/// Gone is fine too.
fn remove_file(path: &Path, limit: Duration) -> ResultType<()> {
    platform::retry_in_use(limit, || match fs::remove_file(path) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.into()),
        _ => Ok(()),
    })
}

fn is_file_with(path: &Path, size: u64, sha256: &str, limit: Duration) -> bool {
    hash_file(path, limit).is_ok_and(|found| found.0 == size && found.1 == sha256)
}

fn list_files(root: &Path, folder: &Path, found: &mut Vec<String>) -> ResultType<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if platform::is_reparse_point(&path)? {
            bail!("link in the payload: {}", path.display());
        }
        if path.is_dir() {
            list_files(root, &path, found)?;
        } else {
            let relative = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            found.push(relative);
        }
    }
    Ok(())
}

/// Returns the manifest when the folder holds exactly its files, with their sizes and hashes.
/// The list returned also names the manifest itself: it is installed like the rest.
pub fn verify_payload(payload: &Path, version: &str) -> ResultType<PayloadManifest> {
    let manifest_path = payload.join(MANIFEST);
    let mut manifest: PayloadManifest = serde_json::from_slice(&fs::read(&manifest_path)?)?;
    if manifest.schema != 1 || manifest.version != version {
        bail!("the payload is version {}, not {version}", manifest.version);
    }
    let mut expected = HashSet::new();
    for file in &manifest.files {
        if !is_plain_relative(&file.path)
            || file.path.eq_ignore_ascii_case(MANIFEST)
            || is_reserved(&file.path)
        {
            bail!("unusable path in the payload: {}", file.path);
        }
        if !expected.insert(file.path.to_lowercase()) {
            bail!("listed twice in the payload: {}", file.path);
        }
        if !is_file_with(
            &payload.join(&file.path),
            file.size_bytes,
            &file.sha256,
            IN_USE_LIMIT,
        ) {
            bail!("missing or changed in the payload: {}", file.path);
        }
    }
    expected.insert(MANIFEST.to_owned());
    let mut found = Vec::new();
    list_files(payload, payload, &mut found)?;
    if let Some(extra) = found.iter().find(|f| !expected.contains(&f.to_lowercase())) {
        bail!("unexpected file in the payload: {extra}");
    }
    for required in [PROGRAM, CORE_LIBRARY] {
        if !expected.contains(&required.to_lowercase()) {
            bail!("the payload has no {required}");
        }
    }
    let (size_bytes, sha256) = hash_file(&manifest_path, IN_USE_LIMIT)?;
    manifest.files.push(PayloadFile {
        path: MANIFEST.to_owned(),
        size_bytes,
        sha256,
    });
    Ok(manifest)
}

/// The updater's own files in the installation folder are never part of a payload.
fn is_reserved(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or(path);
    first.eq_ignore_ascii_case(STAGES) || first.eq_ignore_ascii_case(super::update_gate::GATE_FILE)
}

/// The runner says who it is: brand, version and architecture.
pub fn check_runner(found: &platform::ExeIdentity, version: &str) -> ResultType<()> {
    if found.machine != PE_X64 {
        bail!("not an x64 program");
    }
    if found.product_name != "RaatikDesk" {
        bail!("another product: {}", found.product_name);
    }
    let text = found.product_version.split('+').next().unwrap_or_default();
    let text = match text.strip_suffix(".0") {
        Some(short) if text.split('.').count() == 4 => short,
        _ => text,
    };
    let file_version = format!(
        "{}.{}.{}",
        found.file_version.0, found.file_version.1, found.file_version.2
    );
    if text != version || file_version != version {
        bail!("version {text} ({file_version}), not {version}");
    }
    Ok(())
}

// ---------------------------------------------------------------- the stage

/// The folder of one attempt. Pinned while it is in use: it cannot be renamed or replaced.
pub struct Stage {
    pub path: PathBuf,
    _pins: Vec<File>,
}

impl Stage {
    pub fn create(install_dir: &Path, request: &str) -> ResultType<Self> {
        let install_dir = install_dir.canonicalize()?;
        let stages = install_dir.join(STAGES);
        if fs::symlink_metadata(&stages).is_err() {
            platform::create_protected_dir(&stages, &stage_sddl())?;
        }
        let pin = platform::pin_dir(&stages)?;
        let identity = platform::FileIdentity::of(&pin)?;
        if !platform::is_trusted_owner(&identity.owner)
            || identity.dacl != platform::normalized_dacl(&stage_sddl())?
        {
            bail!("the folder of the updates has other permissions");
        }
        let path = stages.join(request);
        platform::create_protected_dir(&path, &stage_sddl())?;
        let own = platform::pin_dir(&path)?;
        Ok(Self {
            path,
            _pins: vec![pin, own],
        })
    }
}

/// Copies the download into the stage and proves the copy. The returned handle keeps it
/// unchanged; the original may change at will from now on.
pub fn stage_installer(
    source: &Path,
    stage: &Path,
    metadata: &ReleaseMetadata,
) -> Result<(PathBuf, File), UpdateError> {
    let (path, mut staged) =
        copy_download(source, stage, metadata).map_err(failed("copying the download"))?;
    // Only wrong bytes are a reason to download again.
    if !updates::file_matches(&mut staged, metadata.size_bytes, &metadata.sha256) {
        log::error!("update: the download has another size or hash");
        return Err(UpdateError::HashMismatch);
    }
    Ok((path, staged))
}

fn copy_download(
    source: &Path,
    stage: &Path,
    metadata: &ReleaseMetadata,
) -> ResultType<(PathBuf, File)> {
    let mut input = platform::retry_in_use(IN_USE_LIMIT, || platform::open_locked(source))?;
    let path = stage.join(metadata.file_name());
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    std::io::copy(&mut (&mut input).take(metadata.size_bytes + 1), &mut output)?;
    output.sync_all()?;
    drop(output);
    let staged = platform::retry_in_use(IN_USE_LIMIT, || platform::open_locked(&path))?;
    Ok((path, staged))
}

fn extract(installer: &Path, stage: &Path) -> ResultType<PathBuf> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let payload = stage.join(PAYLOAD);
    platform::create_protected_dir(&payload, &stage_sddl())?;
    let mut child = Command::new(installer)
        .arg(EXTRACT_ARG)
        .arg(&payload)
        .current_dir(stage)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let deadline = Instant::now() + EXTRACT_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(payload);
            }
            bail!("unpacking ended with {status}");
        }
        if Instant::now() >= deadline {
            child.kill()?;
            bail!("unpacking took too long");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

// ---------------------------------------------------------------- the record on disk

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Backed up; no file of the installation has been touched.
    Prepared,
    Applying,
    /// Every new file and the version values are in place.
    Committed,
    RollingBack,
    /// Every old file and value is in place.
    RolledBack,
}

impl Phase {
    fn is_final(self) -> bool {
        matches!(self, Self::Committed | Self::RolledBack)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredValue {
    kind: u32,
    bytes: Vec<u8>,
}

/// The version values of the installation in the registry. `None`: the value does not exist.
pub type VersionValues = BTreeMap<String, Option<StoredValue>>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct FileState {
    size: u64,
    sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct FileRecord {
    path: String,
    /// `None`: the update creates this file.
    old: Option<FileState>,
    new: FileState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    schema: u32,
    request: String,
    pub version: String,
    pub phase: Phase,
    /// `stop-service=Y`: the user removed the service on purpose.
    pub keep_service_stopped: bool,
    old_values: VersionValues,
    new_values: VersionValues,
    files: Vec<FileRecord>,
}

#[derive(Serialize, Deserialize)]
struct SealedRecord {
    record: Record,
    sha256: String,
}

impl Record {
    fn seal(&self) -> ResultType<String> {
        Ok(updates::hex(&Sha256::digest(serde_json::to_vec(self)?)))
    }

    pub fn load(stage: &Path) -> ResultType<Self> {
        let sealed: SealedRecord = serde_json::from_slice(&read_file(&stage.join(RECORD))?)?;
        if sealed.record.schema != 1 || sealed.record.seal()? != sealed.sha256 {
            bail!("the update record is damaged");
        }
        Ok(sealed.record)
    }

    fn store(&self, stage: &Path) -> ResultType<()> {
        fault("record")?;
        let bytes = serde_json::to_vec(&SealedRecord {
            sha256: self.seal()?,
            record: self.clone(),
        })?;
        let temporary = stage.join(format!("{RECORD}.new"));
        let mut file = platform::retry_in_use(IN_USE_LIMIT, || Ok(File::create(&temporary)?))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        platform::rename_durably(&temporary, &stage.join(RECORD), true, IN_USE_LIMIT)
    }

    fn enter(&mut self, stage: &Path, phase: Phase) -> ResultType<()> {
        self.phase = phase;
        self.store(stage)
    }
}

fn read_file(path: &Path) -> ResultType<Vec<u8>> {
    platform::retry_in_use(IN_USE_LIMIT, || Ok(fs::read(path)?))
}

/// Appended and flushed before each replacement and after it.
struct Journal(File);

impl Journal {
    fn open(stage: &Path) -> ResultType<Self> {
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        let path = stage.join(JOURNAL);
        platform::retry_in_use(IN_USE_LIMIT, || Ok(Self(options.open(&path)?)))
    }

    fn note(&mut self, event: &str, index: usize) -> ResultType<()> {
        self.0.write_all(format!("{event} {index}\n").as_bytes())?;
        self.0.sync_data()?;
        Ok(())
    }

    /// The files whose replacement began. `None`: unknown, the journal cannot be read.
    fn begun(stage: &Path) -> Option<HashSet<usize>> {
        let path = stage.join(JOURNAL);
        if !path.exists() {
            return Some(HashSet::new());
        }
        let text = read_file(&path).ok()?;
        Some(
            String::from_utf8_lossy(&text)
                .lines()
                .filter_map(|line| line.strip_prefix("begin ")?.parse().ok())
                .collect(),
        )
    }
}

// ---------------------------------------------------------------- files

/// Where a file of the payload goes. Refuses to leave the folder through a link.
fn target_path(target: &Path, relative: &str) -> ResultType<PathBuf> {
    if !is_plain_relative(relative) || is_reserved(relative) {
        bail!("unusable path: {relative}");
    }
    let mut path = target.to_path_buf();
    for name in relative.split('/') {
        path.push(name);
        if fs::symlink_metadata(&path).is_ok() && platform::is_reparse_point(&path)? {
            bail!("link in the installation folder: {}", path.display());
        }
    }
    Ok(path)
}

fn copy_verified(from: &Path, to: &Path, state: &FileState, limit: Duration) -> ResultType<()> {
    let mut input = platform::retry_in_use(limit, || platform::open_locked(from))?;
    let mut output = platform::retry_in_use(limit, || {
        Ok(OpenOptions::new().write(true).create_new(true).open(to)?)
    })?;
    std::io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    drop(output);
    if !is_file_with(to, state.size, &state.sha256, limit) {
        bail!("bad copy of {}", from.display());
    }
    Ok(())
}

fn sibling(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(NEW_SUFFIX);
    PathBuf::from(name)
}

/// Copies every file that will be replaced and writes the first record. Nothing outside the
/// stage changes.
pub fn prepare(
    stage: &Path,
    target: &Path,
    manifest: &PayloadManifest,
    keep_service_stopped: bool,
    old_values: VersionValues,
    new_values: VersionValues,
) -> ResultType<Record> {
    fault("backup")?;
    let backup = stage.join(BACKUP);
    for folder in [BACKUP, ASIDE, FAILED] {
        fs::create_dir(stage.join(folder))?;
    }
    let mut files = Vec::new();
    for file in &manifest.files {
        let path = target_path(target, &file.path)?;
        let old = if fs::symlink_metadata(&path).is_ok() {
            let (size, sha256) = hash_file(&path, IN_USE_LIMIT)?;
            let state = FileState { size, sha256 };
            let copy = backup.join(&file.path);
            fs::create_dir_all(copy.parent().unwrap_or(&backup))?;
            copy_verified(&path, &copy, &state, IN_USE_LIMIT)?;
            Some(state)
        } else {
            None
        };
        files.push(FileRecord {
            path: file.path.clone(),
            old,
            new: FileState {
                size: file.size_bytes,
                sha256: file.sha256.clone(),
            },
        });
    }
    // The program and its library last: until then the old pair still starts, which is what a
    // recovery after a power loss needs.
    files.sort_by_key(|file| {
        if file.path.eq_ignore_ascii_case(PROGRAM) {
            2
        } else if file.path.eq_ignore_ascii_case(CORE_LIBRARY) {
            1
        } else {
            0
        }
    });
    let record = Record {
        schema: 1,
        request: stage
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        version: manifest.version.clone(),
        phase: Phase::Prepared,
        keep_service_stopped,
        old_values,
        new_values,
        files,
    };
    record.store(stage)?;
    Ok(record)
}

/// Replaces the files of the installation by those of `<stage>/payload`. First every new file is
/// written and checked beside the old one, then they change places by renames only, which keeps
/// the time with files of both versions short. A file in use, this very program included, is
/// renamed aside: Windows allows that, not overwriting.
/// The lease proves that no session is running and none can start.
pub fn apply_verified_payload(
    payload: &Path,
    target: &Path,
    _lease: &InstallLease,
) -> Result<(), UpdateError> {
    let apply = || -> ResultType<()> {
        let stage = payload
            .parent()
            .ok_or_else(|| anyhow!("the payload has no stage"))?;
        let mut record = Record::load(stage)?;
        if record.phase != Phase::Prepared {
            bail!("the update is not prepared");
        }
        record.enter(stage, Phase::Applying)?;
        let mut journal = Journal::open(stage)?;
        let mut changes = Vec::new();
        for (index, file) in record.files.iter().enumerate() {
            if file.old.as_ref() == Some(&file.new) {
                continue;
            }
            let path = target_path(target, &file.path)?;
            let new = sibling(&path);
            fs::create_dir_all(path.parent().unwrap_or(target))?;
            fault("copy")?;
            remove_file(&new, IN_USE_LIMIT)?;
            copy_verified(&payload.join(&file.path), &new, &file.new, IN_USE_LIMIT)?;
            changes.push((index, file, path, new));
        }
        for (index, file, path, new) in changes {
            journal.note("begin", index)?;
            if file.old.is_some() {
                let aside = stage.join(ASIDE).join(index.to_string());
                platform::rename_durably(&path, &aside, false, IN_USE_LIMIT)?;
            }
            fault("between")?;
            platform::rename_durably(&new, &path, false, IN_USE_LIMIT)?;
            fault("replaced")?;
            journal.note("done", index)?;
        }
        Ok(())
    };
    apply().map_err(failed("replacing the files"))
}

/// Puts every old file back and proves it. Works from any point of `apply_verified_payload`,
/// and again after it was itself interrupted. Without these files the computer cannot be
/// reached any more, so it is gone twice, with patience for files in use.
fn restore_files(stage: &Path, target: &Path, record: &Record) -> ResultType<()> {
    let deadline = Instant::now() + RESTORE_PATIENCE;
    restore_once(stage, target, record, deadline).or_else(|err| {
        log::error!("update: going back once more: {err:#}");
        restore_once(stage, target, record, deadline)
    })
}

fn restore_once(stage: &Path, target: &Path, record: &Record, deadline: Instant) -> ResultType<()> {
    // Many files that stay locked must not add up to an endless wait.
    let limit = || IN_USE_LIMIT.min(deadline.saturating_duration_since(Instant::now()));
    let begun = Journal::begun(stage);
    let mut problems = 0;
    for (index, file) in record.files.iter().enumerate().rev() {
        let restore = || -> ResultType<()> {
            let path = target_path(target, &file.path)?;
            let new = sibling(&path);
            remove_file(&new, limit()).ok();
            let away = || -> ResultType<()> {
                if fs::symlink_metadata(&path).is_ok() {
                    let name = format!("{index}-{}", uuid::Uuid::new_v4().simple());
                    platform::rename_durably(
                        &path,
                        &stage.join(FAILED).join(name),
                        false,
                        limit(),
                    )?;
                }
                Ok(())
            };
            let Some(old) = &file.old else {
                return if begun.as_ref().map_or(true, |begun| begun.contains(&index)) {
                    away()
                } else {
                    Ok(())
                };
            };
            if is_file_with(&path, old.size, &old.sha256, limit()) {
                return Ok(());
            }
            fault("restore")?;
            let aside = stage.join(ASIDE).join(index.to_string());
            if is_file_with(&aside, old.size, &old.sha256, limit()) {
                away()?;
                match platform::rename_durably(&aside, &path, false, limit()) {
                    Ok(()) => return Ok(()),
                    // The backup holds the same bytes.
                    Err(err) => log::warn!("update: {} stays aside: {err:#}", file.path),
                }
            }
            copy_verified(&stage.join(BACKUP).join(&file.path), &new, old, limit())?;
            away()?;
            platform::rename_durably(&new, &path, false, limit())
        };
        // One stubborn file must not leave the others at the new version.
        if let Err(err) = restore() {
            log::error!("update: cannot restore {}: {err:#}", file.path);
            problems += 1;
        }
    }
    for file in &record.files {
        if let Some(old) = &file.old {
            let path = target_path(target, &file.path)?;
            if !is_file_with(&path, old.size, &old.sha256, limit()) {
                bail!("{} is not the old file ({problems} problems)", file.path);
            }
        }
    }
    if problems > 0 {
        bail!("{problems} files could not be restored");
    }
    Ok(())
}

// ---------------------------------------------------------------- the transaction

/// What the transaction does to the computer besides its files.
pub trait Machine {
    fn report(&mut self, stage: &str);
    /// Can everything that will be stopped be started again?
    fn check(&mut self) -> ResultType<()>;
    fn stop_service(&mut self) -> ResultType<()>;
    /// Registers the service when it is missing, and returns once it runs.
    fn run_service(&mut self) -> ResultType<()>;
    /// Closes every program of the installation, except this one.
    fn close_programs(&mut self) -> ResultType<()>;
    fn write_values(&mut self, values: &VersionValues) -> ResultType<()>;
    /// Starts the new version for the user and waits until it says so itself.
    fn start_new(&mut self, version: &str) -> ResultType<()>;
    /// Does the new service still run, with a server? It says `Running` before it has one.
    fn confirm_running(&mut self) -> ResultType<()>;
    /// Starts the old version for the user, telling it why.
    fn start_old(&mut self, error: UpdateError);
}

/// Steps 8 to 12, after `prepare`. Every way out leaves the old or the new version complete and
/// the service running, unless the user had removed it.
pub fn install(
    stage: &Path,
    target: &Path,
    lease: InstallLease,
    machine: &mut dyn Machine,
) -> Result<(), UpdateError> {
    let mut record = Record::load(stage).map_err(failed("reading the record"))?;
    if let Err(err) = machine.check() {
        log::error!("update: refused before the first stop: {err:#}");
        if let Err(err) = record.enter(stage, Phase::RolledBack) {
            log::error!("update: cannot store the record: {err:#}");
        }
        return Err(UpdateError::InstallFailed);
    }
    machine.report(STAGE_STOPPING);
    if let Err(err) = machine.stop_service() {
        // Nothing was closed or changed: the window that asked is still there.
        log::error!("update: the service does not stop: {err:#}");
        return Err(end(stage, &mut record, lease, machine, false));
    }
    machine.report(STAGE_CLOSING);
    if let Err(err) = machine.close_programs() {
        log::error!("update: a program does not close: {err:#}");
        return Err(end(stage, &mut record, lease, machine, true));
    }
    let mut change = || -> ResultType<()> {
        apply_verified_payload(&stage.join(PAYLOAD), target, &lease)?;
        fault("values")?;
        machine.write_values(&record.new_values)?;
        record.enter(stage, Phase::Committed)?;
        if !record.keep_service_stopped {
            machine.run_service()?;
        }
        machine.start_new(&record.version)?;
        if !record.keep_service_stopped {
            machine.confirm_running()?;
        }
        Ok(())
    };
    match change() {
        Ok(()) => {
            log::info!("updated to {}", record.version);
            // Only now may a session start.
            drop(lease);
            Ok(())
        }
        Err(err) => {
            if is_killed() {
                return Err(UpdateError::InstallFailed);
            }
            log::error!("update: {err:#}; going back to the old version");
            Err(roll_back(stage, target, lease, machine))
        }
    }
}

/// The end of an attempt that changed no file.
fn end(
    stage: &Path,
    record: &mut Record,
    lease: InstallLease,
    machine: &mut dyn Machine,
    programs_closed: bool,
) -> UpdateError {
    if let Err(err) = record.enter(stage, Phase::RolledBack) {
        log::error!("update: cannot store the record: {err:#}");
    }
    let error = finish(record, lease, machine, UpdateError::InstallFailed);
    if programs_closed {
        machine.start_old(error);
    }
    error
}

/// The old version runs again: first the service, then sessions are let in.
fn finish(
    record: &Record,
    lease: InstallLease,
    machine: &mut dyn Machine,
    error: UpdateError,
) -> UpdateError {
    let mut error = error;
    if !record.keep_service_stopped {
        // Without it nobody can reach this computer, so one failure is not the last word.
        if let Err(err) = machine.run_service().or_else(|err| {
            log::error!("update: the service does not start: {err:#}");
            machine.run_service()
        }) {
            log::error!("update: the service does not start again: {err:#}");
            error = UpdateError::RollbackFailed;
        }
    }
    drop(lease);
    error
}

/// Back to the old version, from wherever the attempt stopped, even in another process.
pub fn roll_back(
    stage: &Path,
    target: &Path,
    lease: InstallLease,
    machine: &mut dyn Machine,
) -> UpdateError {
    let mut record = match Record::load(stage) {
        Ok(record) => record,
        Err(err) => {
            // Nothing says which files changed. The service must still run, if it can.
            log::error!("update: cannot go back: {err:#}");
            if let Err(err) = machine.run_service() {
                log::error!("update: the service does not start: {err:#}");
            }
            drop(lease);
            machine.start_old(UpdateError::RollbackFailed);
            return UpdateError::RollbackFailed;
        }
    };
    if let Err(err) = record.enter(stage, Phase::RollingBack) {
        log::error!("update: cannot store the record: {err:#}");
    }
    // The new version may be running already. Files in use can be renamed, so a program that
    // stays is no reason to stop here.
    if let Err(err) = machine.stop_service() {
        log::warn!("update: the service does not stop: {err:#}");
    }
    if let Err(err) = machine.close_programs() {
        log::warn!("update: a program does not close: {err:#}");
    }
    let old_values = record.old_values.clone();
    let files = restore_files(stage, target, &record);
    let values = machine.write_values(&old_values);
    let mut error = UpdateError::InstallFailed;
    for result in [files, values] {
        if let Err(err) = result {
            log::error!("update: going back is not complete: {err:#}");
            error = UpdateError::RollbackFailed;
        }
    }
    if error == UpdateError::InstallFailed {
        if let Err(err) = record.enter(stage, Phase::RolledBack) {
            // Harmless: the next start finds nothing left to restore and says so.
            log::error!("update: cannot store the record: {err:#}");
        }
    }
    let error = finish(&record, lease, machine, error);
    machine.start_old(error);
    error
}

/// The stage of an attempt that was cut off by a crash or a power loss.
pub fn unfinished_stage(install_dir: &Path) -> Option<PathBuf> {
    stages(install_dir).into_iter().find(|stage| {
        stage.join(RECORD).exists()
            && !Record::load(stage).is_ok_and(|record| record.phase.is_final())
    })
}

fn stages(install_dir: &Path) -> Vec<PathBuf> {
    let folder = install_dir.join(STAGES);
    if platform::is_reparse_point(&folder).unwrap_or(true) {
        return Vec::new();
    }
    fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir() && !platform::is_reparse_point(path).unwrap_or(true))
                .collect()
        })
        .unwrap_or_default()
}

/// Removes the stages of finished attempts, except `keep`. Leftovers in use stay until later.
pub fn clean_finished_stages(install_dir: &Path, keep: &Path) {
    for stage in stages(install_dir) {
        let finished = !stage.join(RECORD).exists()
            || Record::load(&stage).is_ok_and(|record| record.phase.is_final());
        if finished && !platform::same_path(&stage, keep) {
            if let Err(err) = fs::remove_dir_all(&stage) {
                log::info!("an old update folder stays for now: {err}");
            }
        }
    }
}

/// Removes what an attempt left that ended before its backup was complete.
pub fn discard_unprepared(install_dir: &Path, request: &str) {
    let stage = install_dir.join(STAGES).join(request);
    if stage.is_dir() && !stage.join(RECORD).exists() {
        if let Err(err) = fs::remove_dir_all(&stage) {
            log::info!("an update folder stays for now: {err}");
        }
    }
}

/// The installer has just written a complete version. An interrupted update must not be undone
/// over it at the next start of the service.
pub fn forget_attempts(install_dir: &Path) {
    for stage in stages(install_dir) {
        let record = stage.join(RECORD);
        if record.exists() {
            // New files that were written beside the old ones and never took their place.
            for file in Record::load(&stage).map_or(Vec::new(), |record| record.files) {
                if let Ok(path) = target_path(install_dir, &file.path) {
                    fs::remove_file(sibling(&path)).ok();
                }
            }
            if let Err(err) = fs::remove_file(&record) {
                log::error!("cannot forget the update in {}: {err}", stage.display());
                continue;
            }
        }
        if let Err(err) = fs::remove_dir_all(&stage) {
            log::info!("an old update folder stays for now: {err}");
        }
    }
}

// ---------------------------------------------------------------- is anybody connected?

/// The second look after the gate: what the server process says about its own sessions.
/// `snapshot`: `Ok(None)` when no server listens, an error when one listens but gives no
/// usable answer.
pub fn judge_server(
    presence: ServicePresence,
    snapshot: &ResultType<Option<UpdateSnapshot>>,
) -> Result<(), UpdateError> {
    match snapshot {
        Ok(Some(snapshot)) => match &snapshot.status {
            UpdateProtocolStatus {
                protocol: RAATIK_UPDATE_PROTOCOL,
                active_count: 0,
                ..
            } => Ok(()),
            UpdateProtocolStatus {
                protocol: RAATIK_UPDATE_PROTOCOL,
                ..
            } => Err(UpdateError::ActiveConnections),
            status => {
                log::warn!("the server speaks update protocol {}", status.protocol);
                Err(UpdateError::StateUnknown)
            }
        },
        // A stopped or removed service has no server, hence no incoming session. Its update must
        // not be refused: that is how a computer with a broken service is repaired.
        Ok(None) if presence != ServicePresence::Active => Ok(()),
        Ok(None) => Err(UpdateError::StateUnknown),
        Err(err) => {
            log::warn!("no update status from the server: {err}");
            Err(UpdateError::StateUnknown)
        }
    }
}

/// How the server and its service are asked. Replaced in tests.
pub struct ServerQuery {
    pub presence: fn() -> ServicePresence,
    pub ask: fn() -> ResultType<Option<UpdateSnapshot>>,
    /// The creation time of a process. Only an elevated process may open the server's.
    pub created: fn(u32) -> ResultType<u64>,
}

impl ServerQuery {
    pub const SYSTEM: Self = Self {
        presence: service_presence,
        ask: || crate::ipc::raatik_update_snapshot(STATUS_TIMEOUT_MS),
        created: |pid| Process::open(pid)?.created(),
    };

    /// For the elevated worker: also proves that the answering process still is the one it was.
    pub fn snapshot_for_worker(&self) -> ResultType<Option<UpdateSnapshot>> {
        let snapshot = (self.ask)()?;
        if let Some(snapshot) = &snapshot {
            if (self.created)(snapshot.status.pid)? != snapshot.status.creation_time {
                bail!("the server process has changed");
            }
        }
        Ok(snapshot)
    }
}

/// The setting alone does not say that the user removed the service: it can come from a policy
/// while the service goes on.
pub fn keeps_service_stopped(stop_service: bool, presence: ServicePresence) -> bool {
    stop_service && presence != ServicePresence::Active
}

fn service_presence() -> ServicePresence {
    platform::service_presence(&crate::get_app_name()).unwrap_or_else(|err| {
        log::warn!("no service status: {err}");
        ServicePresence::Active
    })
}

// ---------------------------------------------------------------- the window's side

/// Runs the worker for `UpdateService::apply`.
pub struct ElevatedInstaller {
    pub scope: Option<UpdateScope>,
    pub server: ServerQuery,
}

impl Installer for ElevatedInstaller {
    fn preflight(&self) -> Result<(), UpdateError> {
        let scope = self
            .scope
            .as_ref()
            .ok_or(UpdateError::UnsupportedInstallation)?;
        drop(try_acquire_install_lease(scope)?);
        // This process is not elevated and may not open the server's. The pipe itself was
        // checked by `ipc::connect`.
        judge_server((self.server.presence)(), &(self.server.ask)())
    }

    fn run(&self, version: &str) -> Result<(), UpdateError> {
        if updates::parse_version(version).is_none() {
            return Err(UpdateError::InvalidMetadata);
        }
        let request = uuid::Uuid::new_v4().to_string();
        let start = || -> ResultType<(PipeServer, Elevation)> {
            let exe = std::env::current_exe()?;
            let user = crate::platform::windows::current_process_user_sid_string()?;
            let pipe = PipeServer::create(&platform::pipe_name(&request), &user)?;
            let arguments = format!(
                "{APPLY_ARG} {request} {version} {} {}",
                std::process::id(),
                platform::current_process_creation_time()?
            );
            Ok((pipe, platform::launch_elevated(&exe, &arguments)?))
        };
        match start().map_err(failed("starting the worker"))? {
            (_, Elevation::Denied) => Err(UpdateError::UacDenied),
            (mut pipe, Elevation::Started(worker)) => {
                follow(&mut pipe, &worker, &request, || {
                    // No session is active, so there is nothing to save.
                    log::info!("closing for the update");
                    crate::platform::quit_gui()
                })
            }
        }
    }
}

/// Reads the worker's messages until it ends. The worker is never stopped from here.
pub fn follow(
    pipe: &mut PipeServer,
    worker: &Process,
    request: &str,
    close: impl Fn(),
) -> Result<(), UpdateError> {
    if let Err(err) = pipe.accept(worker, WORKER_SILENCE) {
        log::error!("update: no word from the worker: {err}");
        return Err(UpdateError::InstallFailed);
    }
    let mut last = Instant::now();
    let mut changing = false;
    loop {
        match pipe.read(PIPE_POLL) {
            PipeRead::Message(message) if message.request_id == request => {
                last = Instant::now();
                if let Some(code) = &message.code {
                    return Err(UpdateError::from_code(code).unwrap_or(UpdateError::InstallFailed));
                }
                changing |= message.stage == STAGE_STOPPING;
                if message.stage == STAGE_CLOSING {
                    close();
                }
            }
            PipeRead::Message(_) => log::warn!("a message of another update was ignored"),
            PipeRead::Timeout | PipeRead::Closed if worker.wait(Duration::ZERO) => {
                log::error!("update: the worker ended without a result");
                return Err(UpdateError::InstallFailed);
            }
            PipeRead::Timeout if !changing && last.elapsed() > WORKER_SILENCE => {
                log::error!("update: the worker is silent");
                return Err(UpdateError::InstallFailed);
            }
            PipeRead::Timeout => {}
            // Do not spin on a broken pipe while the worker goes on.
            PipeRead::Closed => {
                worker.wait(PIPE_POLL);
            }
        }
    }
}

// ---------------------------------------------------------------- the elevated worker

#[derive(Debug, PartialEq, Eq)]
pub struct WorkerRequest {
    pub request: String,
    pub version: String,
    pub initiator_pid: u32,
    pub initiator_created: u64,
}

impl WorkerRequest {
    /// Identifiers only: no path, address or hash is taken from the command line.
    pub fn parse(args: &[String]) -> ResultType<Self> {
        let [request, version, pid, created] = args else {
            bail!("wrong number of arguments");
        };
        let id = uuid::Uuid::parse_str(request)?;
        if id.get_version_num() != 4 || id.to_string() != *request {
            bail!("not a request id");
        }
        if updates::parse_version(version).is_none() {
            bail!("not a version");
        }
        Ok(Self {
            request: request.clone(),
            version: version.clone(),
            initiator_pid: pid.parse()?,
            initiator_created: created.parse()?,
        })
    }
}

fn installed_program() -> ResultType<(PathBuf, UpdateScope)> {
    if !crate::platform::is_elevated(None).unwrap_or(false) {
        bail!("not elevated");
    }
    let scope = UpdateScope::current().ok_or_else(|| anyhow!("not the installed program"))?;
    if crate::platform::windows::is_msi_installed().unwrap_or(false) {
        bail!("installed by an MSI package");
    }
    Ok((std::env::current_exe()?, scope))
}

/// `--raatik-apply <request> <version> <pid> <creation time>`
pub fn run_worker(args: &[String]) {
    updates::ignore_certificate_overrides();
    let started = || -> ResultType<(WorkerRequest, UpdateScope, SystemMachine)> {
        let request = WorkerRequest::parse(args)?;
        let (exe, scope) = installed_program()?;
        let initiator = Initiator::open(request.initiator_pid, request.initiator_created, &exe)?;
        let window = PipeClient::connect(
            &platform::pipe_name(&request.request),
            Some(initiator.process.pid),
        )?;
        let machine = SystemMachine {
            exe,
            request: request.request.clone(),
            version: request.version.clone(),
            initiator: Some(initiator),
            window: Some(window),
            ready: None,
        };
        Ok((request, scope, machine))
    };
    // Whoever started this without being the installed window gets no answer.
    let (request, scope, mut machine) = match started() {
        Ok(started) => started,
        Err(err) => return log::error!("update worker refused: {err:#}"),
    };
    match update(&request, &scope, &mut machine) {
        Ok(()) => {}
        Err(error) => {
            discard_unprepared(scope.install_dir(), &request.request);
            machine.send(STAGE_FAILED, Some(error));
        }
    }
}

/// The first step that writes into the installation, so what would end the attempt before the
/// first stop ends it here already. `install` looks again.
pub fn open_stage(
    machine: &mut dyn Machine,
    install_dir: &Path,
    request: &str,
) -> Result<Stage, UpdateError> {
    machine.check().map_err(failed("checking the services"))?;
    Stage::create(install_dir, request).map_err(failed("creating the stage"))
}

/// Steps 2 to 12.
fn update(
    request: &WorkerRequest,
    scope: &UpdateScope,
    machine: &mut SystemMachine,
) -> Result<(), UpdateError> {
    let server = ServerQuery::SYSTEM;
    machine.report(STAGE_WORKING);
    // An earlier attempt that was cut off comes first, and is all that is done now.
    if let Some(stage) = unfinished_stage(scope.install_dir()) {
        log::warn!("undoing the interrupted update in {}", stage.display());
        Record::load(&stage).map_err(|err| {
            log::error!("update: {err:#}; the installer has to be run");
            UpdateError::RollbackFailed
        })?;
        let lease = try_acquire_install_lease(scope)?;
        judge_server((server.presence)(), &server.snapshot_for_worker())?;
        machine.report(STAGE_STOPPING);
        machine.report(STAGE_CLOSING);
        return Err(roll_back(&stage, scope.install_dir(), lease, machine));
    }
    let initiator = machine
        .initiator
        .as_ref()
        .ok_or(UpdateError::InstallFailed)?;
    let roaming = initiator
        .roaming_folder()
        .map_err(failed("finding the user's folder"))?;
    let user_config = roaming.join(crate::get_app_name()).join("config");

    // The server alone says what the file must be.
    let proxy = match server.snapshot_for_worker() {
        Ok(Some(snapshot)) => snapshot.socks,
        _ => Config::get_socks(),
    };
    let (network, version) = (Network::system(proxy), request.version.clone());
    let metadata =
        updates::run_async(move || async move { network.exact(&version, Utc::now()).await })?;
    if !updates::is_newer(&metadata.version, crate::VERSION) {
        return Err(UpdateError::NotNewer);
    }

    machine.report(STAGE_WORKING);
    let stage = open_stage(machine, scope.install_dir(), &request.request)?;
    let source = metadata.cache_file(&user_config.join("updates").join("v1"));
    let (installer, _staged) = stage_installer(&source, &stage.path, &metadata)?;
    machine.report(STAGE_WORKING);
    let payload = extract(&installer, &stage.path).map_err(failed("unpacking"))?;
    machine.report(STAGE_WORKING);
    let manifest =
        verify_payload(&payload, &metadata.version).map_err(failed("checking the payload"))?;
    platform::exe_identity(&payload.join(PROGRAM))
        .and_then(|found| check_runner(&found, &metadata.version))
        .map_err(failed("checking the program"))?;

    // From here to the end no session can start; a running one ends the attempt.
    let lease = try_acquire_install_lease(scope)?;
    let snapshot = server.snapshot_for_worker();
    let presence = (server.presence)();
    judge_server(presence, &snapshot)?;
    machine.report(STAGE_WORKING);
    let stop_service = match &snapshot {
        Ok(Some(snapshot)) => snapshot.stop_service,
        // No server to ask: the user's own copy of the setting.
        _ => user_removed_service(&user_config),
    };
    let keep_service_stopped = keeps_service_stopped(stop_service, presence);
    let values = new_values(&manifest, &metadata).map_err(failed("the version values"))?;
    let prepared = version_key(KEY_READ)
        .and_then(|key| read_values(&key, &values))
        .and_then(|old_values| {
            prepare(
                &stage.path,
                scope.install_dir(),
                &manifest,
                keep_service_stopped,
                old_values,
                values,
            )
        });
    prepared.map_err(failed("the backup"))?;
    clean_finished_stages(scope.install_dir(), &stage.path);
    install(&stage.path, scope.install_dir(), lease, machine)
}

fn user_removed_service(user_config: &Path) -> bool {
    let file = user_config.join(format!("{}2.toml", crate::get_app_name()));
    config::load_path::<Config2>(file)
        .options
        .get("stop-service")
        .is_some_and(|value| value == "Y")
}

/// Called by the service when it starts: a worker that was cut off by a power loss left the
/// installation half replaced. Another process does the work, since the service itself has to
/// stop for it.
pub fn recover_at_service_start() {
    let Some(scope) = UpdateScope::current() else {
        return;
    };
    let Some(stage) = unfinished_stage(scope.install_dir()) else {
        return;
    };
    // A living worker holds the gate and needs no help.
    match try_acquire_install_lease(&scope) {
        Ok(lease) => drop(lease),
        Err(_) => return,
    }
    if !count_recovery_attempt(&stage) {
        log::error!("the interrupted update could not be undone; the installer has to be run");
        return;
    }
    log::warn!("undoing the interrupted update in {}", stage.display());
    let result = std::env::current_exe().and_then(|exe| Command::new(exe).arg(RECOVER_ARG).spawn());
    if let Err(err) = result {
        log::error!("cannot start the recovery: {err}");
    }
}

/// Recovery ends by starting the service, which looks for work again: a limit is needed.
pub fn count_recovery_attempt(stage: &Path) -> bool {
    let file = stage.join(ATTEMPTS);
    let done: u32 = fs::read_to_string(&file)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    done < MAX_RECOVERY_ATTEMPTS && fs::write(&file, (done + 1).to_string()).is_ok()
}

/// `--raatik-recover`, elevated or as SYSTEM.
pub fn run_recovery() {
    let (exe, scope) = match installed_program() {
        Ok(found) => found,
        Err(err) => return log::error!("recovery refused: {err:#}"),
    };
    let Some(stage) = unfinished_stage(scope.install_dir()) else {
        return;
    };
    let lease = match try_acquire_install_lease(&scope) {
        Ok(lease) => lease,
        Err(err) => return log::error!("recovery postponed: {err}"),
    };
    let mut machine = SystemMachine {
        exe,
        request: String::new(),
        version: String::new(),
        initiator: None,
        window: None,
        ready: None,
    };
    let result = roll_back(&stage, scope.install_dir(), lease, &mut machine);
    log::info!("recovery ended: {result}");
}

// ---------------------------------------------------------------- the version values

const TEXT_VALUES: [&str; 2] = ["DisplayVersion", "Version"];
const PART_VALUES: [&str; 3] = ["VersionMajor", "VersionMinor", "VersionBuild"];

/// The values `install_me` writes for a version.
fn new_values(manifest: &PayloadManifest, metadata: &ReleaseMetadata) -> ResultType<VersionValues> {
    let (major, minor, build) =
        updates::parse_version(&manifest.version).ok_or_else(|| anyhow!("no version"))?;
    let released = metadata
        .released_at()
        .ok_or_else(|| anyhow!("no release date"))?;
    let size: u64 = manifest.files.iter().map(|file| file.size_bytes).sum();
    let mut values = VersionValues::new();
    let mut put = |name: &str, value: RegValue| {
        values.insert(name.to_owned(), Some(stored(&value)));
    };
    for name in TEXT_VALUES {
        put(name, manifest.version.to_reg_value());
    }
    for (name, part) in PART_VALUES.into_iter().zip([major, minor, build]) {
        put(name, (part as u32).to_reg_value());
    }
    // Packed after it was built, so the new program never takes the installed copy, itself, for
    // an older build (`is_installed_lower_version`).
    put(
        "BuildDate",
        released.format("%Y-%m-%d %H:%M").to_string().to_reg_value(),
    );
    put(
        "EstimatedSize",
        u32::try_from(size / 1024)
            .unwrap_or(u32::MAX)
            .to_reg_value(),
    );
    Ok(values)
}

fn stored(value: &RegValue) -> StoredValue {
    StoredValue {
        kind: value.vtype.clone() as u32,
        bytes: value.bytes.clone(),
    }
}

fn version_key(access: u32) -> ResultType<RegKey> {
    let (subkey, _, _, _) = crate::platform::windows::get_install_info();
    let path = subkey
        .strip_prefix("HKEY_LOCAL_MACHINE\\")
        .unwrap_or(&subkey);
    Ok(RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(path, access)?)
}

pub fn read_values(key: &RegKey, names: &VersionValues) -> ResultType<VersionValues> {
    let mut values = VersionValues::new();
    for name in names.keys() {
        let value = match key.get_raw_value(name) {
            Ok(value) => {
                if !matches!(value.vtype, RegType::REG_SZ | RegType::REG_DWORD) {
                    bail!("unexpected type of {name} in the registry");
                }
                Some(stored(&value))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };
        values.insert(name.clone(), value);
    }
    Ok(values)
}

pub fn write_values(key: &RegKey, values: &VersionValues) -> ResultType<()> {
    for (name, value) in values {
        match value {
            Some(value) => key.set_raw_value(
                name,
                &RegValue {
                    vtype: if value.kind == RegType::REG_DWORD as u32 {
                        RegType::REG_DWORD
                    } else {
                        RegType::REG_SZ
                    },
                    bytes: value.bytes.clone(),
                },
            )?,
            None => match key.delete_value(name) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                _ => {}
            },
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- the real computer

/// The programs that end for an update: the installed one, its helper for the privacy screen, and
/// earlier versions of them that were set aside while they ran.
pub fn is_ours(image: &Path, folder: &Path) -> bool {
    use crate::privacy_mode::win_topmost_window::WIN_TOPMOST_INJECTED_PROCESS_EXE;
    [PROGRAM, WIN_TOPMOST_INJECTED_PROCESS_EXE]
        .iter()
        .any(|name| platform::same_path(image, &folder.join(name)))
        || platform::is_inside(image, &folder.join(STAGES))
}

struct SystemMachine {
    exe: PathBuf,
    request: String,
    version: String,
    initiator: Option<Initiator>,
    /// The window that asked. Losing it changes nothing.
    window: Option<PipeClient>,
    /// Where the new version reports, under the same name as the window's pipe.
    ready: Option<PipeServer>,
}

impl SystemMachine {
    fn send(&mut self, stage: &str, error: Option<UpdateError>) {
        let message = PipeMessage {
            request_id: self.request.clone(),
            stage: stage.to_owned(),
            code: error.map(|error| error.code().to_owned()),
            version: self.version.clone(),
        };
        if let Some(window) = &mut self.window {
            if let Err(err) = window.send(&message) {
                log::info!("the window that asked is gone: {err}");
                self.window = None;
            }
        }
    }

    fn folder(&self) -> &Path {
        self.exe.parent().unwrap_or(&self.exe)
    }
}

impl Machine for SystemMachine {
    fn report(&mut self, stage: &str) {
        self.send(stage, None);
    }

    fn check(&mut self) -> ResultType<()> {
        platform::check_services(&crate::get_app_name())
    }

    fn confirm_running(&mut self) -> ResultType<()> {
        platform::confirm_service(
            &crate::get_app_name(),
            &self.exe,
            CONFIRM_TIMEOUT,
            CONFIRM_SETTLE,
        )
    }

    fn stop_service(&mut self) -> ResultType<()> {
        platform::stop_service(&crate::get_app_name(), SERVICE_TIMEOUT, STOP_AGAIN)
    }

    fn run_service(&mut self) -> ResultType<()> {
        platform::run_service(&crate::get_app_name(), &self.exe, SERVICE_TIMEOUT)
    }

    fn close_programs(&mut self) -> ResultType<()> {
        // Every one of them is found by the path of its program, and kept by handle.
        let folder = self.folder().canonicalize()?;
        let programs = platform::processes_of(|image| is_ours(image, &folder))?;
        platform::post_close(&programs);
        let deadline = Instant::now() + CLOSE_TIMEOUT;
        for program in &programs {
            if program.wait(deadline.saturating_duration_since(Instant::now())) {
                continue;
            }
            log::warn!("ending process {}, which did not close", program.pid);
            program.terminate()?;
            if !program.wait(Duration::from_secs(5)) {
                bail!("process {} does not end", program.pid);
            }
        }
        self.window = None;
        // Made before any file changes: without it the new version could not report.
        if let (None, Some(initiator)) = (&self.ready, &self.initiator) {
            self.ready = Some(PipeServer::create(
                &platform::pipe_name(&self.request),
                &initiator.sid,
            )?);
        }
        Ok(())
    }

    fn write_values(&mut self, values: &VersionValues) -> ResultType<()> {
        write_values(&version_key(KEY_READ | KEY_SET_VALUE)?, values)
    }

    fn start_new(&mut self, version: &str) -> ResultType<()> {
        let (Some(initiator), Some(pipe)) = (&self.initiator, &mut self.ready) else {
            bail!("nobody to start the new version for");
        };
        let name = platform::pipe_name(&self.request);
        let arguments = format!("{READY_PIPE_ARG} {name} {REQUEST_ARG} {}", self.request);
        let program = initiator.launch(&self.exe, &arguments)?;
        wait_ready(pipe, &program, &self.request, version, READY_TIMEOUT)
    }

    fn start_old(&mut self, error: UpdateError) {
        self.ready = None;
        let Some(initiator) = &self.initiator else {
            return;
        };
        let arguments = format!("{RESULT_ARG} {}", error.code());
        if let Err(err) = initiator.launch(&self.exe, &arguments) {
            log::error!("cannot start the program for the user: {err:#}");
        }
    }
}

/// The new version has to say itself, from the very process that was started, that it runs.
pub fn wait_ready(
    pipe: &mut PipeServer,
    program: &Process,
    request: &str,
    version: &str,
    limit: Duration,
) -> ResultType<()> {
    let deadline = Instant::now() + limit;
    pipe.accept(program, limit)?;
    match pipe.read(deadline.saturating_duration_since(Instant::now())) {
        PipeRead::Message(message)
            if message.request_id == request
                && message.stage == STAGE_READY
                && message.version == version =>
        {
            Ok(())
        }
        PipeRead::Message(message) => bail!("version {} started", message.version),
        PipeRead::Timeout | PipeRead::Closed => bail!("the new version did not report"),
    }
}

// ---------------------------------------------------------------- the start of the window

/// What the worker put on the command line of the window it starts.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct StartArguments {
    pub ready: Option<(String, String)>,
    pub result: Option<UpdateError>,
}

/// Takes the worker's arguments out of `args`; the rest of the program never sees them.
pub fn take_start_arguments(args: &mut Vec<String>) -> StartArguments {
    let mut take = |name: &str| -> Option<String> {
        let at = args.iter().position(|arg| arg == name)?;
        args.remove(at);
        (at < args.len()).then(|| args.remove(at))
    };
    let (pipe, request) = (take(READY_PIPE_ARG), take(REQUEST_ARG));
    let result = take(RESULT_ARG).and_then(|code| UpdateError::from_code(&code));
    // The pipe can only be the one that belongs to the request.
    let ready = pipe.zip(request).filter(|(pipe, request)| {
        uuid::Uuid::parse_str(request).is_ok() && *pipe == platform::pipe_name(request)
    });
    StartArguments { ready, result }
}

/// Tells the worker which version runs, before anything else is started.
pub fn report_start(start: StartArguments) {
    if let Some(error) = start.result {
        updates::set_previous_result(error);
    }
    if let Some((pipe, request)) = start.ready {
        let message = PipeMessage {
            request_id: request,
            stage: STAGE_READY.to_owned(),
            code: None,
            version: crate::VERSION.to_owned(),
        };
        let sent = PipeClient::connect(&pipe, None).and_then(|mut pipe| pipe.send(&message));
        if let Err(err) = sent {
            log::error!("cannot report to the update worker: {err}");
        }
    }
}

// ---------------------------------------------------------------- faults, in tests only

#[cfg(not(test))]
#[inline(always)]
fn fault(_point: &str) -> ResultType<()> {
    Ok(())
}

#[cfg(not(test))]
fn is_killed() -> bool {
    false
}

#[cfg(test)]
pub(super) use faults::{fault, is_killed};

#[cfg(test)]
pub(super) mod faults {
    use hbb_common::{bail, ResultType};
    use std::cell::{Cell, RefCell};

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Fault {
        /// The step fails.
        Fail,
        /// The worker is gone: nothing after this point runs.
        Kill,
        /// The process really ends here.
        Exit,
    }

    thread_local! {
        static PLAN: RefCell<Vec<(&'static str, usize, Fault)>> = RefCell::new(Vec::new());
        static KILLED: Cell<bool> = Cell::new(false);
    }

    /// At the `nth` passage (from 1) of `point`.
    pub fn plan(point: &'static str, nth: usize, fault: Fault) {
        PLAN.with(|plan| plan.borrow_mut().push((point, nth, fault)));
    }

    pub fn clear() {
        PLAN.with(|plan| plan.borrow_mut().clear());
        KILLED.with(|killed| killed.set(false));
    }

    pub fn fault(point: &str) -> ResultType<()> {
        let due = PLAN.with(|plan| {
            let mut plan = plan.borrow_mut();
            let mut due = None;
            for entry in plan.iter_mut().filter(|entry| entry.0 == point) {
                entry.1 = entry.1.wrapping_sub(1);
                if entry.1 == 0 {
                    due = Some(entry.2);
                }
            }
            due
        });
        match due {
            None => Ok(()),
            Some(Fault::Fail) => bail!("planned fault at {point}"),
            Some(Fault::Kill) => {
                KILLED.with(|killed| killed.set(true));
                bail!("the worker ends at {point}")
            }
            Some(Fault::Exit) => std::process::exit(77),
        }
    }

    pub fn is_killed() -> bool {
        KILLED.with(|killed| killed.get())
    }
}
