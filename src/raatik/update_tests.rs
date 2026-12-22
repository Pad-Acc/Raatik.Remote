//! Tests of `updates`, `update_gate` and `update_install`. Every folder is a temporary one, every
//! server a local one, and the service, the registry and the user's programs are played by
//! `FakeMachine`. The real settings, `Config` included, are never read or written.

use super::{
    update_gate::*,
    update_install::{
        faults::{self, Fault},
        *,
    },
    update_platform::{self as platform, ExeIdentity, PipeMessage, PipeRead, PipeServer, *},
    updates::*,
};
use crate::ipc::{UpdateProtocolStatus, UpdateSnapshot};
use hbb_common::{
    bail,
    chrono::{DateTime, TimeZone, Utc},
    tokio, ResultType,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{BufRead, BufReader, Write},
    net::{IpAddr, SocketAddr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicI64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const FIXTURES: &str = include_str!(
    "../../docs/superpowers/plans/2026-11-08-raatikdesk-examples/update-fixtures.json"
);
const HELPER_ENV: &str = "RAATIK_UPDATE_TEST_HELPER";
const REQUEST: &str = "11111111-1111-4111-8111-111111111111";

fn fixtures() -> Value {
    serde_json::from_str(FIXTURES).unwrap()
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("raatik-update-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&path).unwrap();
        // As the updater sees it: no short names, no links on the way.
        Self(path.canonicalize().unwrap())
    }
}

impl std::ops::Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn sha(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !check() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs one of the `helper_*` tests below in a second process.
fn helper(name: &str, value: &str) -> Child {
    let module = module_path!().split_once("::").unwrap().1;
    Command::new(std::env::current_exe().unwrap())
        .args([&format!("{module}::{name}"), "--exact", "--nocapture"])
        .env(HELPER_ENV, value)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

fn wait_for_line(child: &mut Child, wanted: &str) {
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap() > 0 {
        if line.contains(wanted) {
            return;
        }
        line.clear();
    }
    panic!("the helper ended without {wanted}");
}

// ---------------------------------------------------------------- metadata

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap()
}

fn metadata_with(patch: Value) -> Value {
    let mut metadata = fixtures()["metadata"].clone();
    for (key, value) in patch.as_object().unwrap() {
        metadata[key] = value.clone();
    }
    metadata
}

fn parse(value: &Value) -> Result<ReleaseMetadata, UpdateError> {
    ReleaseMetadata::parse(value.to_string().as_bytes(), now())
}

#[test]
fn versions_compare_as_numbers() {
    for case in fixtures()["version_cases"].as_array().unwrap() {
        assert_eq!(
            is_newer(
                case["latest"].as_str().unwrap(),
                case["current"].as_str().unwrap()
            ),
            case["newer"].as_bool().unwrap(),
            "{case}"
        );
    }
    assert_eq!(parse_version("2027.0.1"), Some((2027, 0, 1)));
    for bad in [
        "",
        "1.2",
        "1.2.3.4",
        "1.2.03",
        "1.2.-3",
        "1.2.+3",
        "1.2.3-a",
        "1.2.3+4",
        "v1.2.3",
        " 1.2.3",
        "1.2.2147483648",
        "1..3",
    ] {
        assert_eq!(parse_version(bad), None, "{bad}");
        assert!(!is_newer(bad, "0.0.1"), "{bad}");
    }
    assert!(!is_newer("2027.0.2", "unknown"));
}

#[test]
fn metadata_accepts_only_our_release() {
    assert!(parse(&fixtures()["metadata"]).is_ok());
    for case in fixtures()["bad_metadata_cases"].as_array().unwrap() {
        let error = parse(&metadata_with(case["patch"].clone())).unwrap_err();
        assert_eq!(error.code(), case["error"].as_str().unwrap(), "{case}");
    }
    for key in fixtures()["metadata"].as_object().unwrap().keys() {
        let mut metadata = fixtures()["metadata"].clone();
        metadata.as_object_mut().unwrap().remove(key);
        assert_eq!(parse(&metadata), Err(UpdateError::InvalidMetadata), "{key}");
    }
    for (patch, good) in [
        (json!({"platform": "windows-arm64"}), false),
        (json!({"sizeBytes": 2147483648u64}), true),
        (json!({"sizeBytes": 2147483649u64}), false),
        (json!({"sizeBytes": -1}), false),
        (
            json!({"sha256": "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"}),
            false,
        ),
        (json!({"releaseDate": "2026-11-08T08:00:00.123456Z"}), true),
        (json!({"releaseDate": "2026-11-08T08:00:00+00:00"}), true),
        (json!({"releaseDate": "2026-11-08T09:04:59Z"}), true),
        (json!({"releaseDate": "2026-11-08T09:05:01Z"}), false),
        (json!({"releaseDate": "2026-11-08T08:00:00+03:30"}), false),
        (json!({"releaseDate": "yesterday"}), false),
    ] {
        assert_eq!(
            parse(&metadata_with(patch.clone())).is_ok(),
            good,
            "{patch}"
        );
    }
    let mut long = fixtures()["metadata"].to_string().into_bytes();
    long.resize(65536, b' ');
    assert!(ReleaseMetadata::parse(&long, now()).is_ok());
    long.push(b' ');
    assert_eq!(
        ReleaseMetadata::parse(&long, now()),
        Err(UpdateError::InvalidMetadata)
    );
}

#[test]
fn download_address_is_pinned_to_our_folder() {
    const BASE: &str = "https://drive.raatik.com/download-private/raatikdesk-updates";
    let long = format!("{BASE}/a.exe?token={}", "t".repeat(2048));
    for (url, good) in [
        (format!("{BASE}/a.exe?token=t"), true),
        (format!("{BASE}/2027/a%20b.exe?token=t"), true),
        (
            "https://drive.raatik.com:443/download-private/raatikdesk-updates/a?token=t".into(),
            true,
        ),
        (
            "https://drive.raatik.com:444/download-private/raatikdesk-updates/a?token=t".into(),
            false,
        ),
        (
            "https://drive.raatik.com.evil.com/download-private/raatikdesk-updates/a?token=t"
                .into(),
            false,
        ),
        (
            "https://u:p@drive.raatik.com/download-private/raatikdesk-updates/a?token=t".into(),
            false,
        ),
        (
            "https://drive.raatik.com/download-private/autofi/a?token=t".into(),
            false,
        ),
        (
            "https://drive.raatik.com/download-private/raatikdesk-updates?token=t".into(),
            false,
        ),
        (format!("{BASE}/?token=t"), false),
        (format!("{BASE}//a?token=t"), false),
        (format!("{BASE}/../autofi/a?token=t"), false),
        (format!("{BASE}/%2e%2e/a?token=t"), false),
        (format!("{BASE}/./a?token=t"), false),
        (format!("{BASE}/a%2fb?token=t"), false),
        (format!("{BASE}/a%5Cb?token=t"), false),
        (format!("{BASE}/a\\b?token=t"), false),
        (format!("{BASE}/a%252fb?token=t"), false),
        (format!("{BASE}/a%zz?token=t"), false),
        (format!("{BASE}/a.exe"), false),
        (format!("{BASE}/a.exe?token="), false),
        (format!("{BASE}/a.exe?token=t&token=u"), false),
        (format!("{BASE}/a.exe?token=t&x=1"), false),
        (format!("{BASE}/a.exe?key=t"), false),
        (format!("{BASE}/a.exe?token=t#f"), false),
        (long, false),
    ] {
        let metadata = metadata_with(json!({ "downloadUrl": url }));
        assert_eq!(parse(&metadata).is_ok(), good, "{url}");
    }
}

#[test]
fn only_the_listed_address_classes_are_refused() {
    for ip in [
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.1",
        "127.0.0.1",
        "169.254.1.1",
        "0.0.0.0",
        "224.0.0.1",
        "::1",
        "::",
        "ff02::1",
        "fe80::1",
        "fd00::1",
        "::ffff:192.168.1.1",
    ] {
        assert!(is_forbidden_address(ip.parse().unwrap()), "{ip}");
    }
    // 198.18.0.0/15 is what VPN clients answer for every name.
    for ip in [
        "198.18.0.1",
        "198.19.255.254",
        "185.143.233.1",
        "172.32.0.1",
        "2606:4700::1",
        "::ffff:198.18.0.1",
    ] {
        assert!(!is_forbidden_address(ip.parse().unwrap()), "{ip}");
    }
}

#[test]
fn states_have_the_agreed_wire_form() {
    for wire in fixtures()["states"].as_array().unwrap() {
        let state: UpdateState = serde_json::from_value(wire.clone()).unwrap();
        // Every field is present, null or not.
        let written: Value = serde_json::from_str(&state.to_json()).unwrap();
        assert_eq!(&written, wire);
    }
    for error in [
        "network",
        "tls",
        "invalid_metadata",
        "not_newer",
        "download_failed",
        "hash_mismatch",
        "busy",
        "active_connections",
        "state_unknown",
        "invalid_token",
        "uac_denied",
        "install_failed",
        "rollback_failed",
        "unsupported_installation",
    ] {
        let parsed = UpdateError::from_code(error).unwrap();
        assert_eq!(parsed.code(), error);
        assert_eq!(serde_json::to_value(parsed).unwrap(), json!(error));
    }
}

#[test]
fn secrets_are_kept_out_of_messages() {
    let metadata = parse(&fixtures()["metadata"]).unwrap();
    assert!(!format!("{metadata:?}").contains("fixture-not-valid"));
    let clean = redact(
        "error (https://drive.raatik.com/a?token=SECRET) then \"https://s3.example/b?X-Amz-Signature=SECRET&x=1\": closed",
    );
    assert!(!clean.contains("SECRET"), "{clean}");
    assert!(
        clean.ends_with(": closed") && clean.contains("drive.raatik.com/a?)"),
        "{clean}"
    );
}

// ---------------------------------------------------------------- a local server

#[derive(Clone, Default)]
struct Reply {
    status: u16,
    location: Option<String>,
    body: Vec<u8>,
    /// Declared instead of the real length.
    length: Option<usize>,
    /// Sends the first half, then nothing.
    stalls: bool,
}

fn body(status: u16, body: impl Into<Vec<u8>>) -> Reply {
    Reply {
        status,
        body: body.into(),
        ..Default::default()
    }
}

fn redirect(to: &str) -> Reply {
    Reply {
        status: 307,
        location: Some(to.to_owned()),
        ..Default::default()
    }
}

/// Answers for every host name, keyed by `host/path?query`, and keeps what was asked.
#[derive(Clone)]
struct Server {
    address: SocketAddr,
    replies: Arc<Mutex<HashMap<String, Reply>>>,
    requests: Arc<Mutex<Vec<(String, String)>>>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            address: listener.local_addr().unwrap(),
            replies: Default::default(),
            requests: Default::default(),
        };
        let shared = server.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let server = shared.clone();
                std::thread::spawn(move || server.answer(stream));
            }
        });
        server
    }

    fn answer(&self, mut stream: std::net::TcpStream) {
        let mut head = String::new();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        while reader.read_line(&mut head).unwrap_or(0) > 0 && !head.ends_with("\r\n\r\n") {}
        let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
        let host = head
            .lines()
            .find_map(|line| {
                line.to_lowercase()
                    .strip_prefix("host: ")
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let key = format!("{host}{path}");
        self.requests.lock().unwrap().push((key.clone(), head));
        let reply = self
            .replies
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .unwrap_or_else(|| body(500, "no such route"));
        let location = reply
            .location
            .map(|to| format!("Location: {to}\r\n"))
            .unwrap_or_default();
        let length = reply.length.unwrap_or(reply.body.len());
        write!(
            stream,
            "HTTP/1.1 {} X\r\nContent-Length: {length}\r\nConnection: close\r\n{location}\r\n",
            reply.status
        )
        .ok();
        if reply.stalls {
            stream.write_all(&reply.body[..reply.body.len() / 2]).ok();
            stream.flush().ok();
            std::thread::sleep(Duration::from_secs(25));
        } else {
            stream.write_all(&reply.body).ok();
        }
    }

    fn set(&self, key: &str, reply: Reply) {
        self.replies.lock().unwrap().insert(key.to_owned(), reply);
    }

    fn asked(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests.iter().map(|request| request.0.clone()).collect()
    }

    fn network(&self) -> Network {
        let address = self.address;
        Network {
            lookup: Arc::new(move |_| Ok(vec![address])),
            forbidden: |_| false,
            proxy: None,
            plain_wire: true,
        }
    }
}

const LATEST: &str = "api.raatik.com/api/Updates/raatikdesk/latest";
const EXACT: &str = "api.raatik.com/api/Updates/raatikdesk/versions/2026.11.9";
const FILE: &str =
    "drive.raatik.com/download-private/raatikdesk-updates/RaatikDesk-2026.11.9-install.exe?token=fixture-not-valid";
const STORED: &str = "storage.example/bucket/key?X-Amz-Signature=presigned&X-Amz-Expires=3600";

/// An installer that never starts anything.
struct FakeInstaller {
    preflight: Mutex<Result<(), UpdateError>>,
    result: UpdateError,
    runs: AtomicUsize,
    gate: Option<UpdateScope>,
}

impl Installer for Arc<FakeInstaller> {
    fn preflight(&self) -> Result<(), UpdateError> {
        if let Some(scope) = &self.gate {
            drop(try_acquire_install_lease(scope)?);
        }
        *self.preflight.lock().unwrap()
    }
    fn run(&self, version: &str) -> Result<(), UpdateError> {
        assert_eq!(version, "2026.11.9");
        self.runs.fetch_add(1, Ordering::SeqCst);
        Err(self.result)
    }
}

struct Bench {
    root: TempDir,
    server: Server,
    installer: Arc<FakeInstaller>,
    clock: Arc<AtomicI64>,
    last_check: Arc<Mutex<Option<i64>>>,
    service: UpdateService,
}

impl Bench {
    fn new() -> Self {
        Self::with(InstallationKind::Installed, UpdateError::UacDenied, None)
    }

    fn with(kind: InstallationKind, result: UpdateError, gate: Option<UpdateScope>) -> Self {
        let root = TempDir::new();
        let server = Server::start();
        let release = fixtures()["metadata"].to_string();
        server.set(LATEST, body(200, release.clone()));
        server.set(EXACT, body(200, release));
        server.set(FILE, redirect(&format!("https://{STORED}")));
        server.set(STORED, body(200, "abc"));
        let installer = Arc::new(FakeInstaller {
            preflight: Mutex::new(Ok(())),
            result,
            runs: AtomicUsize::new(0),
            gate,
        });
        let clock = Arc::new(AtomicI64::new(now().timestamp_millis()));
        let last_check = Arc::new(Mutex::new(None));
        let (network, time) = (server.network(), clock.clone());
        let (read, write) = (last_check.clone(), last_check.clone());
        let service = UpdateService::new(Environment {
            root: root.join("updates").join("v1"),
            current_version: "2026.11.8".to_owned(),
            installation_kind: kind,
            network: Box::new(move || network.clone()),
            now: Box::new(move || {
                Utc.timestamp_millis_opt(time.load(Ordering::SeqCst))
                    .unwrap()
            }),
            last_check: Box::new(move || *read.lock().unwrap()),
            set_last_check: Box::new(move |at| *write.lock().unwrap() = Some(at)),
            installer: Box::new(installer.clone()),
        });
        Self {
            root,
            server,
            installer,
            clock,
            last_check,
            service,
        }
    }

    fn file(&self) -> PathBuf {
        let metadata = parse(&fixtures()["metadata"]).unwrap();
        metadata.cache_file(&self.root.join("updates").join("v1"))
    }

    fn part(&self) -> PathBuf {
        self.file().with_extension("exe.part")
    }

    /// Checks, downloads and returns the state it ends in.
    fn download(&self) -> UpdateState {
        self.service.check(true).unwrap();
        self.download_again()
    }

    fn download_again(&self) -> UpdateState {
        let started = self.service.download("2026.11.9".to_owned()).unwrap();
        assert_eq!(started.state, UpdatePhase::Downloading);
        self.settled()
    }

    fn settled(&self) -> UpdateState {
        eventually("the download ends", || {
            self.service.state().state != UpdatePhase::Downloading
        });
        self.service.state()
    }

    fn assert_failed(&self, state: &UpdateState, error: UpdateError) {
        assert_eq!(state.state, UpdatePhase::Error);
        assert_eq!(state.error_code, Some(error));
        assert_eq!(state.install_token, None);
        assert!(!self.part().exists() && !self.file().exists());
    }
}

#[test]
fn download_follows_the_drive_to_the_storage_and_leaks_nothing() {
    let bench = Bench::new();
    assert_eq!(bench.service.state().state, UpdatePhase::Idle);
    let state = bench.service.check(false).unwrap();
    assert_eq!(state.state, UpdatePhase::Available);
    assert_eq!(
        bench.server.asked(),
        [LATEST],
        "a check only reads metadata"
    );

    let state = bench.download_again();
    assert_eq!(state.state, UpdatePhase::Ready);
    assert_eq!(state.received_bytes, 3);
    let token = uuid::Uuid::parse_str(&state.install_token.unwrap()).unwrap();
    assert_eq!(token.get_version_num(), 4);
    assert_eq!(fs::read(bench.file()).unwrap(), b"abc");
    assert!(!bench.part().exists());
    // The exact version was asked again, and each address kept its own query.
    assert_eq!(bench.server.asked(), [LATEST, EXACT, FILE, STORED]);
    let agent = format!("user-agent: raatikdesk/{}\r\n", crate::VERSION);
    for (key, head) in bench.server.requests.lock().unwrap().iter() {
        let head = head.to_lowercase();
        assert!(head.contains(&agent), "{head}");
        for forbidden in ["authorization:", "cookie:", "license", "referer:"] {
            assert!(!head.contains(forbidden), "{head}");
        }
        if key == STORED {
            assert!(!head.contains("fixture-not-valid"));
        }
    }
    assert_eq!(bench.installer.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn user_agent_is_the_one_the_firewall_accepts() {
    assert_eq!(user_agent(), format!("RaatikDesk/{}", crate::VERSION));
    assert!(parse_version(user_agent().strip_prefix("RaatikDesk/").unwrap()).is_some());
}

#[test]
fn bad_redirects_end_the_download() {
    let hop = |n: u32| format!("storage.example/hop{n}");
    let bench = Bench::new();
    // Three redirects are fine, the fourth is not.
    bench
        .server
        .set(FILE, redirect(&format!("https://{}", hop(1))));
    bench.server.set(&hop(1), redirect("/hop2"));
    bench
        .server
        .set(&hop(2), redirect(&format!("https://{STORED}")));
    assert_eq!(bench.download().state, UpdatePhase::Ready);

    let bench = Bench::new();
    bench
        .server
        .set(FILE, redirect(&format!("https://{}", hop(1))));
    bench.server.set(&hop(1), redirect("/hop2"));
    bench.server.set(&hop(2), redirect("/hop3"));
    bench
        .server
        .set(&hop(3), redirect(&format!("https://{STORED}")));
    bench.assert_failed(&bench.download(), UpdateError::DownloadFailed);
    assert!(!bench.server.asked().contains(&STORED.to_owned()));

    for target in [
        "http://storage.example/plain",
        "ftp://storage.example/x",
        "https://user:pass@storage.example/x",
        "file:///c:/x",
    ] {
        let bench = Bench::new();
        bench.server.set(FILE, redirect(target));
        bench.assert_failed(&bench.download(), UpdateError::DownloadFailed);
        assert_eq!(bench.server.asked().last().unwrap(), FILE, "{target}");
    }
}

#[test]
fn addresses_inside_the_local_network_are_never_contacted() {
    // The real rule, with the local server standing for the public one only by name.
    let server = Server::start();
    let asked = |answer: &'static str, target: &str| {
        let public: SocketAddr = server.address;
        let network = Network {
            lookup: Arc::new(move |host| {
                Ok(match host {
                    "storage.example" => {
                        vec![SocketAddr::new(answer.parse().unwrap(), public.port())]
                    }
                    _ => vec![public],
                })
            }),
            // 127.0.0.1 is where the test server has to be.
            forbidden: |ip| ip != IpAddr::from([127, 0, 0, 1]) && is_forbidden_address(ip),
            proxy: None,
            plain_wire: true,
        };
        let bench = Bench::new();
        bench.server.set(FILE, redirect(target));
        let time = now();
        let service = UpdateService::new(Environment {
            root: bench.root.join("updates").join("v1"),
            current_version: "2026.11.8".to_owned(),
            installation_kind: InstallationKind::Installed,
            network: Box::new(move || network.clone()),
            now: Box::new(move || time),
            last_check: Box::new(|| None),
            set_last_check: Box::new(|_| {}),
            installer: Box::new(bench.installer.clone()),
        });
        for (key, reply) in bench.server.replies.lock().unwrap().iter() {
            server.set(key, reply.clone());
        }
        service.check(true).unwrap();
        service.download("2026.11.9".to_owned()).unwrap();
        eventually("the download ends", || {
            service.state().state != UpdatePhase::Downloading
        });
        let state = service.state();
        assert_eq!(state.state, UpdatePhase::Error, "{answer} {target}");
        assert_eq!(state.install_token, None);
    };
    for answer in ["10.0.0.1", "192.168.1.1", "169.254.1.1", "::1", "fe80::1"] {
        asked(answer, "https://storage.example/x");
    }
    for literal in ["10.0.0.1", "169.254.169.254", "[::1]", "[::ffff:10.0.0.1]"] {
        asked("10.0.0.1", &format!("https://{literal}/x"));
    }
}

#[test]
fn a_server_without_tls_is_refused() {
    let server = Server::start();
    let network = Network {
        plain_wire: false,
        ..server.network()
    };
    let result = run_async(move || async move { network.latest(now()).await });
    assert!(
        matches!(result, Err(UpdateError::Tls) | Err(UpdateError::Network)),
        "{result:?}"
    );
    let requests = server.requests.lock().unwrap();
    assert!(requests.iter().all(|request| !request.1.contains("GET ")));
}

#[test]
fn metadata_does_not_come_from_another_server() {
    let bench = Bench::new();
    bench
        .server
        .set(LATEST, redirect("https://storage.example/latest"));
    let release = fixtures()["metadata"].to_string();
    bench
        .server
        .set("storage.example/latest", body(200, release.clone()));
    let state = bench.service.check(true).unwrap();
    assert_eq!(state.error_code, Some(UpdateError::InvalidMetadata));
    assert_eq!(bench.server.asked(), [LATEST]);

    bench.server.set(LATEST, redirect("/moved"));
    bench.server.set("api.raatik.com/moved", body(200, release));
    let state = bench.service.check(true).unwrap();
    assert_eq!(state.state, UpdatePhase::Available);

    bench.server.set(LATEST, body(200, vec![b' '; 65537]));
    let state = bench.service.check(true).unwrap();
    assert_eq!(state.state, UpdatePhase::Error);
    assert_eq!(state.error_code, Some(UpdateError::InvalidMetadata));
}

#[test]
fn a_wrong_file_never_becomes_ready() {
    for (reply, error) in [
        (body(200, "ab"), UpdateError::DownloadFailed),
        (body(200, "abcd"), UpdateError::DownloadFailed),
        (body(200, "abd"), UpdateError::HashMismatch),
        (body(503, "abc"), UpdateError::DownloadFailed),
        (
            Reply {
                length: Some(3),
                ..body(200, "ab")
            },
            UpdateError::DownloadFailed,
        ),
    ] {
        let bench = Bench::new();
        bench.server.set(STORED, reply);
        bench.assert_failed(&bench.download(), error);
        // The next click starts at the drive again and succeeds.
        bench.server.set(STORED, body(200, "abc"));
        assert_eq!(bench.download_again().state, UpdatePhase::Ready);
        let asked = bench.server.asked();
        assert_eq!(asked.iter().filter(|key| *key == FILE).count(), 2);
    }
}

#[test]
fn the_release_is_checked_again_before_the_download() {
    let bench = Bench::new();
    bench.service.check(true).unwrap();
    bench.server.set(
        EXACT,
        body(
            200,
            metadata_with(json!({"version": "2026.11.10"})).to_string(),
        ),
    );
    bench.assert_failed(&bench.download_again(), UpdateError::InvalidMetadata);
    assert!(!bench.server.asked().contains(&FILE.to_owned()));
    // Only the version that is shown can be asked for.
    let other = bench.service.download("2026.11.10".to_owned());
    assert_eq!(other, Err(UpdateError::InvalidMetadata));
}

#[test]
fn cancel_removes_the_part_and_keeps_the_offer() {
    let bench = Bench::new();
    bench.server.set(
        STORED,
        Reply {
            stalls: true,
            ..body(200, "abc")
        },
    );
    bench.service.check(true).unwrap();
    bench.service.download("2026.11.9".to_owned()).unwrap();
    eventually("the first byte", || {
        bench.service.state().received_bytes == 1
    });
    // One job at a time, here and in another window.
    assert_eq!(bench.service.check(true), Err(UpdateError::Busy));
    assert_eq!(
        bench.service.download("2026.11.9".to_owned()),
        Err(UpdateError::Busy)
    );
    let asked = Instant::now();
    bench.service.cancel().unwrap();
    let state = bench.settled();
    assert!(asked.elapsed() < Duration::from_secs(5));
    assert_eq!(state.state, UpdatePhase::Available);
    assert_eq!((state.install_token, state.error_code), (None, None));
    assert!(!bench.part().exists() && !bench.file().exists());
    bench.server.set(STORED, body(200, "abc"));
    eventually("the lock of the first job is free", || {
        !matches!(
            bench.service.download("2026.11.9".to_owned()),
            Err(UpdateError::Busy)
        )
    });
    assert_eq!(bench.settled().state, UpdatePhase::Ready);
}

#[test]
fn another_window_downloading_means_busy() {
    let bench = Bench::new();
    bench.service.check(true).unwrap();
    let root = bench.root.join("updates").join("v1");
    let mut other = helper("helper_holds_download_lock", &root.to_string_lossy());
    wait_for_line(&mut other, "HELD");
    assert_eq!(
        bench.service.download("2026.11.9".to_owned()),
        Err(UpdateError::Busy)
    );
    other.kill().unwrap();
    other.wait().unwrap();
    eventually("the lock dies with its owner", || {
        bench.service.download("2026.11.9".to_owned()).is_ok()
    });
    assert_eq!(bench.settled().state, UpdatePhase::Ready);
}

#[test]
fn helper_holds_download_lock() {
    let Ok(root) = std::env::var(HELPER_ENV) else {
        return;
    };
    let _lock = lock_downloads(Path::new(&root)).unwrap();
    println!("HELD");
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn a_ready_file_cannot_be_changed_and_an_old_one_is_hashed_again() {
    let bench = Bench::new();
    assert_eq!(bench.download().state, UpdatePhase::Ready);
    let file = bench.file();
    assert!(fs::write(&file, "bad").is_err());
    assert!(fs::remove_file(&file).is_err());
    assert!(fs::rename(&file, file.with_extension("moved")).is_err());

    // A new start of the program: same length, other bytes.
    let root = bench.root.join("updates").join("v1");
    drop(bench.service);
    eventually("the file is free", || fs::write(&file, "bad").is_ok());
    let again = Bench::new();
    let target = again.file();
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, "bad").unwrap();
    let state = again.download();
    assert_eq!(state.state, UpdatePhase::Ready);
    assert_eq!(fs::read(&target).unwrap(), b"abc");
    assert_eq!(
        fs::read(target.with_extension("exe.invalid")).unwrap(),
        b"bad"
    );
    assert!(again.server.asked().contains(&STORED.to_owned()));
    // Only this user, SYSTEM and administrators get in.
    let folder = platform::pin_dir(&root).unwrap();
    let user = crate::platform::windows::current_process_user_sid_string().unwrap();
    assert_eq!(
        FileIdentity::of(&folder).unwrap().dacl,
        normalized_dacl(&format!(
            "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{user})"
        ))
        .unwrap()
    );
}

#[test]
fn a_good_cached_file_needs_no_second_download() {
    let bench = Bench::new();
    fs::create_dir_all(bench.file().parent().unwrap()).unwrap();
    fs::write(bench.file(), "abc").unwrap();
    assert_eq!(bench.download().state, UpdatePhase::Ready);
    assert_eq!(bench.server.asked(), [LATEST, EXACT]);
}

#[test]
fn background_checks_are_a_day_apart() {
    const HOUR: i64 = 3_600_000;
    let bench = Bench::new();
    bench
        .server
        .set(LATEST, body(404, r#"{"code":"release_not_found"}"#));
    assert_eq!(
        bench.service.check(false).unwrap().state,
        UpdatePhase::Current
    );
    let first = bench.clock.load(Ordering::SeqCst);
    assert_eq!(*bench.last_check.lock().unwrap(), Some(first));
    bench.clock.store(first + 24 * HOUR - 1, Ordering::SeqCst);
    assert_eq!(
        bench.service.check(false).unwrap().state,
        UpdatePhase::Current
    );
    assert_eq!(bench.server.asked().len(), 1);
    bench.service.check(true).unwrap();
    assert_eq!(
        bench.server.asked().len(),
        2,
        "the user's check does not wait"
    );
    // The clock went back: one check, then a day again.
    bench.clock.store(first - HOUR, Ordering::SeqCst);
    bench.service.check(false).unwrap();
    bench.service.check(false).unwrap();
    assert_eq!(bench.server.asked().len(), 3);
    // A failure is not a successful check.
    bench.clock.store(first + 48 * HOUR, Ordering::SeqCst);
    bench.server.set(LATEST, body(404, "<html>"));
    let state = bench.service.check(false).unwrap();
    assert_eq!(state.error_code, Some(UpdateError::Network));
    assert_eq!(*bench.last_check.lock().unwrap(), Some(first - HOUR));
}

#[test]
fn an_equal_or_older_release_is_not_offered() {
    for version in ["2026.11.8", "2026.9.30"] {
        let bench = Bench::new();
        let release = metadata_with(json!({ "version": version })).to_string();
        bench.server.set(LATEST, body(200, release));
        let state = bench.service.check(true).unwrap();
        assert_eq!((state.state, state.metadata), (UpdatePhase::Current, None));
    }
}

// ---------------------------------------------------------------- apply

#[test]
fn a_session_blocks_and_its_end_installs_nothing_by_itself() {
    let folder = TempDir::new();
    create_gate(&folder).unwrap();
    let scope = UpdateScope::Installed {
        install_dir: folder.to_path_buf(),
    };
    let bench = Bench::with(
        InstallationKind::Installed,
        UpdateError::UacDenied,
        Some(scope),
    );
    let token = bench.download().install_token.unwrap();
    let runs = || bench.installer.runs.load(Ordering::SeqCst);

    // The session lives in another process.
    let mut session = helper("helper_holds_connection_lease", &folder.to_string_lossy());
    wait_for_line(&mut session, "HELD");
    assert_eq!(
        bench.service.apply(token.clone()),
        Err(UpdateError::ActiveConnections)
    );
    let state = bench.service.state();
    assert_eq!(state.state, UpdatePhase::Blocked);
    assert_eq!(state.error_code, Some(UpdateError::ActiveConnections));
    assert_eq!(state.install_token.as_ref(), Some(&token));
    assert_eq!(runs(), 0);

    session.kill().unwrap();
    session.wait().unwrap();
    eventually("ready again", || {
        bench.service.state().state == UpdatePhase::Ready
    });
    assert_eq!(bench.service.state().error_code, None);
    assert_eq!(runs(), 0, "only a new click installs");

    // The new click. The user says no to Windows: the file stays ready.
    bench.service.apply(token.clone()).unwrap();
    eventually("the answer", || {
        bench.service.state().state == UpdatePhase::Ready
    });
    let state = bench.service.state();
    assert_eq!(state.error_code, Some(UpdateError::UacDenied));
    assert_eq!(state.install_token, Some(token));
    assert_eq!(runs(), 1);
}

#[test]
fn only_the_token_of_the_ready_file_installs() {
    let bench = Bench::new();
    assert_eq!(
        bench.service.apply(REQUEST.to_owned()),
        Err(UpdateError::InvalidToken)
    );
    bench.download();
    assert_eq!(
        bench.service.apply(REQUEST.to_owned()),
        Err(UpdateError::InvalidToken)
    );
    assert_eq!(bench.installer.runs.load(Ordering::SeqCst), 0);
    *bench.installer.preflight.lock().unwrap() = Err(UpdateError::StateUnknown);
    let token = bench.service.state().install_token.unwrap();
    assert_eq!(bench.service.apply(token), Err(UpdateError::StateUnknown));
    assert_eq!(bench.service.state().state, UpdatePhase::Blocked);
    assert_eq!(bench.installer.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn an_msi_installation_sees_the_version_and_installs_nothing() {
    let bench = Bench::with(InstallationKind::Msi, UpdateError::UacDenied, None);
    let state = bench.service.check(true).unwrap();
    assert_eq!(state.state, UpdatePhase::Available);
    assert_eq!(state.installation_kind, InstallationKind::Msi);
    let unsupported = UpdateError::UnsupportedInstallation;
    assert_eq!(bench.service.download("2026.11.9".into()), Err(unsupported));
    assert_eq!(bench.service.apply(REQUEST.into()), Err(unsupported));
}

#[test]
fn the_result_of_the_last_attempt_is_shown_once_started() {
    let bench = Bench::new();
    bench.service.report_previous(UpdateError::InstallFailed);
    let state = bench.service.state();
    assert_eq!(state.state, UpdatePhase::Error);
    assert_eq!(state.error_code, Some(UpdateError::InstallFailed));
    assert_eq!(bench.download().state, UpdatePhase::Ready);
}

// ---------------------------------------------------------------- the gate

fn gated_folder() -> (TempDir, UpdateScope) {
    let folder = TempDir::new();
    create_gate(&folder).unwrap();
    let scope = UpdateScope::Installed {
        install_dir: folder.to_path_buf(),
    };
    (folder, scope)
}

#[test]
fn helper_holds_connection_lease() {
    let Ok(folder) = std::env::var(HELPER_ENV) else {
        return;
    };
    let _lease = acquire_connection_lease(&UpdateScope::Installed {
        install_dir: folder.into(),
    })
    .unwrap();
    println!("HELD");
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn helper_holds_install_lease() {
    let Ok(folder) = std::env::var(HELPER_ENV) else {
        return;
    };
    let _lease = try_acquire_install_lease(&UpdateScope::Installed {
        install_dir: folder.into(),
    })
    .unwrap();
    println!("HELD");
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn sessions_and_installation_exclude_each_other() {
    let (_folder, scope) = gated_folder();
    let first = acquire_connection_lease(&scope).unwrap();
    let second = acquire_connection_lease(&scope).unwrap();
    drop(first);
    assert_eq!(
        try_acquire_install_lease(&scope).unwrap_err(),
        UpdateError::ActiveConnections,
        "one session is enough"
    );
    drop(second);
    let install = try_acquire_install_lease(&scope).unwrap();
    assert_eq!(
        acquire_connection_lease(&scope).unwrap_err(),
        UpdateError::Busy
    );
    assert_eq!(
        try_acquire_install_lease(&scope).unwrap_err(),
        UpdateError::ActiveConnections
    );
    drop(install);
    assert!(acquire_connection_lease(&scope).is_ok());
}

#[tokio::test]
async fn an_installation_turns_sessions_away_until_its_owner_ends() {
    let (folder, scope) = gated_folder();
    let mut worker = helper("helper_holds_install_lease", &folder.to_string_lossy());
    wait_for_line(&mut worker, "HELD");
    let error = admit_session_in(&scope).await.unwrap_err().to_string();
    assert_eq!(error, UPDATE_IN_PROGRESS);
    assert!(
        crate::client::check_if_retry("error", "Connection Error", &error, false),
        "the window tries again by itself"
    );
    // The owner crashes while a session waits.
    let killer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        worker.kill().unwrap();
        worker.wait().unwrap();
    });
    let lease = admit_session_in(&scope).await.unwrap();
    assert!(lease.is_some());
    killer.join().unwrap();
}

#[tokio::test]
async fn without_a_usable_gate_sessions_go_on_and_updates_do_not() {
    let folder = TempDir::new();
    let scope = UpdateScope::Installed {
        install_dir: folder.to_path_buf(),
    };
    let unknown = UpdateError::StateUnknown;
    assert!(admit_session_in(&scope).await.unwrap().is_none());
    assert_eq!(try_acquire_install_lease(&scope).unwrap_err(), unknown);

    // Someone else's file under that name.
    let gate = folder.join(GATE_FILE);
    fs::write(&gate, "").unwrap();
    assert!(admit_session_in(&scope).await.unwrap().is_none());
    assert_eq!(try_acquire_install_lease(&scope).unwrap_err(), unknown);

    // The installer repairs it, and keeps a good one.
    create_gate(&folder).unwrap();
    let session = admit_session_in(&scope).await.unwrap();
    assert!(session.is_some());
    create_gate(&folder).unwrap();
    assert!(
        fs::remove_file(&gate).is_err(),
        "a used gate stays in place"
    );
    assert!(fs::rename(&gate, folder.join("x")).is_err());
    assert_eq!(
        try_acquire_install_lease(&scope).unwrap_err(),
        UpdateError::ActiveConnections
    );
}

fn answer(protocol: u32, active_count: u32) -> ResultType<Option<UpdateSnapshot>> {
    Ok(Some(UpdateSnapshot {
        status: UpdateProtocolStatus {
            protocol,
            pid: 1,
            creation_time: 1,
            version: String::new(),
            active_count,
        },
        stop_service: false,
        socks: None,
    }))
}

#[test]
fn the_server_has_the_last_word_about_sessions() {
    use ServicePresence::*;
    for presence in [NotRegistered, Stopped, Active] {
        assert_eq!(judge_server(presence, &answer(1, 0)), Ok(()));
        assert_eq!(
            judge_server(presence, &answer(1, 1)),
            Err(UpdateError::ActiveConnections)
        );
        for unknown in [answer(2, 0), Err(hbb_common::anyhow::anyhow!("old server"))] {
            assert_eq!(
                judge_server(presence, &unknown),
                Err(UpdateError::StateUnknown)
            );
        }
    }
    assert_eq!(
        judge_server(Active, &Ok(None)),
        Err(UpdateError::StateUnknown)
    );
    // No service, no server: nobody can be connected to this computer.
    assert_eq!(judge_server(Stopped, &Ok(None)), Ok(()));
    assert_eq!(judge_server(NotRegistered, &Ok(None)), Ok(()));
}

// ---------------------------------------------------------------- the payload

const OLD: &[(&str, &str)] = &[
    ("RaatikDesk.exe", "old program"),
    ("librustdesk.dll", "old library"),
    ("data/app.so", "old data"),
    ("data/same.txt", "same"),
];
const NEW: &[(&str, &str)] = &[
    ("RaatikDesk.exe", "new program, longer"),
    ("data/app.so", "new data"),
    ("data/same.txt", "same"),
    ("data/new/created.txt", "created"),
    ("librustdesk.dll", "new library"),
];
/// Found in the folder and no part of any version.
const EXTRA: &[(&str, &str)] = &[
    ("RuntimeBroker_rustdesk.exe", "broker"),
    ("Uninstall RaatikDesk.lnk", "link"),
];

fn write_files(folder: &Path, files: &[(&str, &str)]) {
    for (path, content) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

fn write_payload(folder: &Path, files: &[(&str, &str)], version: &str) {
    write_files(folder, files);
    let list: Vec<Value> = files
        .iter()
        .map(|(path, content)| {
            json!({"path": path, "sizeBytes": content.len(), "sha256": sha(content.as_bytes())})
        })
        .collect();
    let manifest = json!({"schema": 1, "version": version, "files": list});
    fs::write(folder.join("raatik-payload.json"), manifest.to_string()).unwrap();
}

#[test]
fn the_payload_is_exactly_its_inventory() {
    let check = |change: &dyn Fn(&Path)| {
        let folder = TempDir::new();
        write_payload(&folder, NEW, "2027.0.2");
        change(&folder);
        verify_payload(&folder, "2027.0.2")
    };
    let manifest = check(&|_| {}).unwrap();
    assert_eq!(
        manifest.files.len(),
        NEW.len() + 1,
        "the inventory itself too"
    );
    let edit = |folder: &Path, change: &dyn Fn(&mut Value)| {
        let path = folder.join("raatik-payload.json");
        let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        change(&mut manifest);
        fs::write(path, manifest.to_string()).unwrap();
    };
    let bad: Vec<(&str, Box<dyn Fn(&Path)>)> = vec![
        (
            "extra",
            Box::new(|f| fs::write(f.join("evil.dll"), "x").unwrap()),
        ),
        (
            "missing",
            Box::new(|f| fs::remove_file(f.join("data/app.so")).unwrap()),
        ),
        (
            "changed",
            Box::new(|f| fs::write(f.join("data/app.so"), "NEW data").unwrap()),
        ),
        (
            "no inventory",
            Box::new(|f| fs::remove_file(f.join("raatik-payload.json")).unwrap()),
        ),
        (
            "version",
            Box::new(move |f| edit(f, &|m| m["version"] = json!("2027.0.3"))),
        ),
        (
            "schema",
            Box::new(move |f| edit(f, &|m| m["schema"] = json!(2))),
        ),
        (
            "twice",
            Box::new(move |f| {
                edit(f, &|m| {
                    let mut copy = m["files"][0].clone();
                    copy["path"] = json!("raatikdesk.EXE");
                    m["files"].as_array_mut().unwrap().push(copy);
                })
            }),
        ),
    ];
    for (name, change) in &bad {
        assert!(check(change.as_ref()).is_err(), "{name}");
    }
    for path in [
        "../x",
        "/x",
        "C:/x",
        "a//b",
        "a\\b",
        "a/../b",
        "x.",
        "a:b",
        "",
        ".raatik-updates/x",
        ".raatik-update-gate.lock",
    ] {
        let result = check(&|folder| {
            edit(folder, &|m| {
                m["files"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"path": path, "sizeBytes": 0, "sha256": sha(b"")}))
            })
        });
        let error = result.unwrap_err().to_string();
        assert!(error.contains("unusable path"), "{path}: {error}");
    }
    let folder = TempDir::new();
    write_payload(&folder, &NEW[1..], "2027.0.2");
    assert!(verify_payload(&folder, "2027.0.2").is_err(), "no program");
}

#[test]
fn the_program_says_who_it_is() {
    let good = ExeIdentity {
        machine: 0x8664,
        product_name: "RaatikDesk".into(),
        product_version: "2027.0.2+63".into(),
        file_version: (2027, 0, 2),
    };
    assert!(check_runner(&good, "2027.0.2").is_ok());
    for text in ["2027.0.2", "2027.0.2.0"] {
        let found = ExeIdentity {
            product_version: text.into(),
            ..good.clone()
        };
        assert!(check_runner(&found, "2027.0.2").is_ok(), "{text}");
    }
    for bad in [
        ExeIdentity {
            machine: 0x14c,
            ..good.clone()
        },
        ExeIdentity {
            product_name: "RustDesk".into(),
            ..good.clone()
        },
        ExeIdentity {
            product_version: "2027.0.1+63".into(),
            ..good.clone()
        },
        ExeIdentity {
            file_version: (2027, 0, 1),
            ..good.clone()
        },
    ] {
        assert!(check_runner(&bad, "2027.0.2").is_err(), "{bad:?}");
    }
    // The reader itself, on a program every Windows has.
    let system = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32\\cmd.exe");
    let found = exe_identity(&system).unwrap();
    assert_eq!(found.machine, 0x8664);
    assert!(found.product_name.contains("Windows") && found.file_version.0 >= 6);
    let text = TempDir::new();
    fs::write(text.join("a.exe"), "abc").unwrap();
    assert!(exe_identity(&text.join("a.exe")).is_err());
}

#[test]
fn the_download_is_copied_checked_and_held() {
    let metadata = parse(&fixtures()["metadata"]).unwrap();
    let folder = TempDir::new();
    let source = folder.join("download.exe");
    for bad in ["abd", "ab", "abcd"] {
        fs::write(&source, bad).unwrap();
        let stage = Stage::create(&folder, &uuid::Uuid::new_v4().to_string()).unwrap();
        assert!(stage_installer(&source, &stage.path, &metadata).is_err());
    }
    fs::write(&source, "abc").unwrap();
    let stage = Stage::create(&folder, REQUEST).unwrap();
    let (staged, _held) = stage_installer(&source, &stage.path, &metadata).unwrap();
    // The user may change the original now; the copy cannot be touched, nor its folder.
    fs::write(&source, "bad").unwrap();
    assert_eq!(fs::read(&staged).unwrap(), b"abc");
    assert!(fs::write(&staged, "bad").is_err());
    assert!(fs::remove_file(&staged).is_err());
    assert!(fs::rename(&stage.path, folder.join("moved")).is_err());
    assert!(fs::rename(folder.join(".raatik-updates"), folder.join("moved")).is_err());
    assert!(
        Stage::create(&folder, REQUEST).is_err(),
        "never a used stage"
    );
    // A folder somebody prepared is not used.
    let other = TempDir::new();
    fs::create_dir(other.join(".raatik-updates")).unwrap();
    assert!(Stage::create(&other, REQUEST).is_err());
}

// ---------------------------------------------------------------- the transaction

#[derive(Default)]
struct FakeMachine {
    events: Vec<String>,
    service_running: bool,
    service_registered: bool,
    values: VersionValues,
    /// Steps that fail, each as often as it is listed.
    failing: Vec<&'static str>,
    scope: Option<UpdateScope>,
}

impl FakeMachine {
    fn step(&mut self, step: &str) -> ResultType<()> {
        self.events.push(step.to_owned());
        if let Some(at) = self.failing.iter().position(|failing| *failing == step) {
            self.failing.remove(at);
            bail!("planned failure of {step}");
        }
        Ok(())
    }

    fn assert_gate_closed(&self) {
        let scope = self.scope.as_ref().unwrap();
        assert_eq!(
            acquire_connection_lease(scope).unwrap_err(),
            UpdateError::Busy,
            "no session may start during the transaction"
        );
    }
}

impl Machine for FakeMachine {
    fn report(&mut self, _stage: &str) {}
    fn stop_service(&mut self) -> ResultType<()> {
        self.assert_gate_closed();
        self.step("stop service")?;
        self.service_running = false;
        Ok(())
    }
    fn run_service(&mut self) -> ResultType<()> {
        self.assert_gate_closed();
        self.step("run service")?;
        self.service_registered = true;
        self.service_running = true;
        Ok(())
    }
    fn close_programs(&mut self) -> ResultType<()> {
        self.assert_gate_closed();
        self.step("close programs")
    }
    fn write_values(&mut self, values: &VersionValues) -> ResultType<()> {
        self.step("write values")?;
        self.values = values.clone();
        Ok(())
    }
    fn start_new(&mut self, version: &str) -> ResultType<()> {
        self.assert_gate_closed();
        assert_eq!(version, "2027.0.2");
        self.step("start new")
    }
    fn start_old(&mut self, error: UpdateError) {
        self.events.push(format!("start old: {error}"));
    }
}

struct Install {
    folder: TempDir,
    stage: Stage,
    machine: FakeMachine,
}

fn values(version: &str) -> VersionValues {
    let text = version.encode_utf16().chain([0]);
    let bytes: Vec<u8> = text.flat_map(|unit| unit.to_le_bytes()).collect();
    let stored = serde_json::from_value(json!({"kind": 1, "bytes": bytes})).unwrap();
    // The old version had no BuildDate.
    let mut values = BTreeMap::from([("DisplayVersion".to_owned(), Some(stored))]);
    values.insert(
        "BuildDate".to_owned(),
        (version == "new")
            .then(|| serde_json::from_value(json!({"kind": 1, "bytes": [50, 0, 0, 0]})).unwrap()),
    );
    values
}

impl Install {
    fn new(keep_service_stopped: bool) -> Self {
        faults::clear();
        let folder = TempDir::new();
        create_gate(&folder).unwrap();
        write_files(&folder, OLD);
        write_files(&folder, EXTRA);
        let stage = Stage::create(&folder, REQUEST).unwrap();
        let payload = stage.path.join("payload");
        write_payload(&payload, NEW, "2027.0.2");
        let manifest = verify_payload(&payload, "2027.0.2").unwrap();
        let machine = FakeMachine {
            service_running: !keep_service_stopped,
            service_registered: !keep_service_stopped,
            values: values("old"),
            scope: Some(UpdateScope::Installed {
                install_dir: folder.to_path_buf(),
            }),
            ..Default::default()
        };
        prepare(
            &stage.path,
            &folder,
            &manifest,
            keep_service_stopped,
            values("old"),
            values("new"),
        )
        .unwrap();
        Self {
            folder,
            stage,
            machine,
        }
    }

    fn scope(&self) -> UpdateScope {
        self.machine.scope.clone().unwrap()
    }

    fn run(&mut self) -> Result<(), UpdateError> {
        let lease = try_acquire_install_lease(&self.scope()).unwrap();
        install(&self.stage.path, &self.folder, lease, &mut self.machine)
    }

    fn recover(&mut self) -> UpdateError {
        faults::clear();
        let stage = unfinished_stage(&self.folder).expect("an unfinished stage");
        let lease = try_acquire_install_lease(&self.scope()).unwrap();
        roll_back(&stage, &self.folder, lease, &mut self.machine)
    }

    /// Every file outside the updater's own folder.
    fn files(&self) -> BTreeMap<String, String> {
        fn walk(root: &Path, folder: &Path, found: &mut BTreeMap<String, String>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(root).unwrap().to_string_lossy();
                let name = name.replace('\\', "/");
                if name.starts_with(".raatik-") {
                    continue;
                }
                if path.is_dir() {
                    walk(root, &path, found);
                } else {
                    found.insert(name, fs::read_to_string(&path).unwrap());
                }
            }
        }
        let mut found = BTreeMap::new();
        walk(&self.folder, &self.folder, &mut found);
        found
    }

    fn assert_old(&self, when: &str) {
        let expected: BTreeMap<String, String> = OLD
            .iter()
            .chain(EXTRA)
            .map(|(path, content)| (path.to_string(), content.to_string()))
            .collect();
        assert_eq!(self.files(), expected, "{when}");
        assert_eq!(self.machine.values, values("old"), "{when}");
        assert_eq!(unfinished_stage(&self.folder), None, "{when}");
        assert!(
            try_acquire_install_lease(&self.scope()).is_ok(),
            "the gate is open again: {when}"
        );
    }

    fn assert_new(&self) {
        let mut files = self.files();
        assert!(files.remove("raatik-payload.json").is_some());
        let expected: BTreeMap<String, String> = NEW
            .iter()
            .chain(EXTRA)
            .map(|(path, content)| (path.to_string(), content.to_string()))
            .collect();
        assert_eq!(files, expected);
        assert_eq!(self.machine.values, values("new"));
    }
}

#[test]
fn an_update_replaces_the_files_and_ends_with_the_service_running() {
    let mut update = Install::new(false);
    // Stopped by a fault of its own before the update.
    update.machine.service_running = false;
    update.machine.service_registered = false;
    assert_eq!(update.run(), Ok(()));
    update.assert_new();
    assert!(update.machine.service_running && update.machine.service_registered);
    assert_eq!(
        update.machine.events,
        [
            "stop service",
            "close programs",
            "write values",
            "run service",
            "start new"
        ]
    );
    assert!(acquire_connection_lease(&update.scope()).is_ok());
    // The program and its library were the last to change.
    let record = Record::load(&update.stage.path).unwrap();
    assert_eq!(record.phase, Phase::Committed);
    let journal = fs::read_to_string(update.stage.path.join("journal.log")).unwrap();
    let last: Vec<&str> = journal.lines().rev().take(4).collect();
    assert_eq!(last, ["done 5", "begin 5", "done 4", "begin 4"]);
}

#[test]
fn a_service_the_user_removed_stays_away() {
    let mut update = Install::new(true);
    assert_eq!(update.run(), Ok(()));
    update.assert_new();
    assert!(!update.machine.service_registered);

    let mut update = Install::new(true);
    update.machine.failing = vec!["start new"];
    assert_eq!(update.run(), Err(UpdateError::InstallFailed));
    update.assert_old("after a rollback");
    assert!(!update.machine.service_registered);
}

#[test]
fn nothing_is_stopped_when_the_backup_fails() {
    for point in ["backup", "record"] {
        let update = Install::new(false);
        let stage = Stage::create(&update.folder, &uuid::Uuid::new_v4().to_string()).unwrap();
        let payload = update.stage.path.join("payload");
        let manifest = verify_payload(&payload, "2027.0.2").unwrap();
        faults::plan(point, 1, Fault::Fail);
        let result = prepare(
            &stage.path,
            &update.folder,
            &manifest,
            false,
            values("old"),
            values("new"),
        );
        assert!(result.is_err());
        assert!(update.machine.events.is_empty() && update.machine.service_running);
        assert!(!stage.path.join("transaction.json").exists());
    }
}

/// Every step that can fail, on its own.
#[test]
fn every_failure_brings_the_old_version_back() {
    let replaced = NEW.len(); // Four changed or created files and the inventory.
    let mut plans: Vec<(&'static str, usize)> = vec![("values", 1)];
    for point in ["copy", "between", "replaced"] {
        plans.extend((1..=replaced).map(|nth| (point, nth)));
    }
    // Entering `applying` and `committed`.
    plans.extend([("record", 1), ("record", 2)]);
    for (point, nth) in plans {
        let mut update = Install::new(false);
        faults::plan(point, nth, Fault::Fail);
        let when = format!("{point} {nth}");
        assert_eq!(update.run(), Err(UpdateError::InstallFailed), "{when}");
        update.assert_old(&when);
        assert!(update.machine.service_running, "{when}");
        assert_eq!(
            update.machine.events.last().unwrap(),
            "start old: install_failed",
            "{when}"
        );
    }
    faults::clear();
    for step in ["write values", "run service", "start new"] {
        let mut update = Install::new(false);
        update.machine.failing = vec![step];
        assert_eq!(update.run(), Err(UpdateError::InstallFailed), "{step}");
        update.assert_old(step);
        assert!(update.machine.service_running, "{step}");
    }
}

#[test]
fn a_service_or_program_that_does_not_stop_ends_the_attempt() {
    let mut update = Install::new(false);
    update.machine.failing = vec!["stop service"];
    assert_eq!(update.run(), Err(UpdateError::InstallFailed));
    update.assert_old("stop service");
    // The window was not closed, so it is not started again.
    assert_eq!(update.machine.events, ["stop service", "run service"]);

    let mut update = Install::new(false);
    update.machine.failing = vec!["close programs"];
    assert_eq!(update.run(), Err(UpdateError::InstallFailed));
    update.assert_old("close programs");
    assert!(update.machine.service_running);
    assert_eq!(
        update.machine.events,
        [
            "stop service",
            "close programs",
            "run service",
            "start old: install_failed"
        ]
    );
}

#[test]
fn an_incomplete_way_back_is_never_called_a_success() {
    // The service does not come back, twice.
    let mut update = Install::new(false);
    update.machine.failing = vec!["start new", "run service", "run service", "run service"];
    // The first failure is the update's own start of the service.
    assert_eq!(update.run(), Err(UpdateError::RollbackFailed));

    // Files that can be restored from nowhere: the record stays open for the next try.
    let mut update = Install::new(false);
    faults::plan("replaced", 2, Fault::Fail);
    faults::plan("restore", 1, Fault::Fail);
    assert_eq!(update.run(), Err(UpdateError::RollbackFailed));
    assert!(update.machine.service_running, "it is tried in any case");
    assert_eq!(
        update.machine.events.last().unwrap(),
        "start old: rollback_failed"
    );
    assert_eq!(update.recover(), UpdateError::InstallFailed);
    update.assert_old("second try");
}

#[test]
fn a_worker_that_vanishes_is_undone_later() {
    for point in ["copy", "between", "replaced"] {
        for nth in 1..=NEW.len() {
            let mut update = Install::new(false);
            faults::plan(point, nth, Fault::Kill);
            assert!(update.run().is_err());
            let when = format!("{point} {nth}");
            assert!(!update.machine.service_running, "nothing ran after: {when}");
            assert_eq!(update.recover(), UpdateError::InstallFailed, "{when}");
            update.assert_old(&when);
            assert!(update.machine.service_running, "{when}");
        }
    }
    // And when the way back is cut off as well.
    for nth in 1..=2 {
        let mut update = Install::new(false);
        faults::plan("replaced", 4, Fault::Kill);
        assert!(update.run().is_err());
        faults::clear();
        faults::plan("restore", nth, Fault::Fail);
        let stage = update.stage.path.clone();
        let lease = try_acquire_install_lease(&update.scope()).unwrap();
        let first = roll_back(&stage, &update.folder, lease, &mut update.machine);
        assert_eq!(first, UpdateError::RollbackFailed);
        assert_eq!(update.recover(), UpdateError::InstallFailed);
        update.assert_old("after two attempts");
    }
}

#[test]
fn helper_dies_while_replacing() {
    let Ok(value) = std::env::var(HELPER_ENV) else {
        return;
    };
    let (nth, folder) = value.split_once('|').unwrap();
    let folder = PathBuf::from(folder);
    faults::clear();
    faults::plan("replaced", nth.parse().unwrap(), Fault::Exit);
    let scope = UpdateScope::Installed {
        install_dir: folder.clone(),
    };
    let lease = try_acquire_install_lease(&scope).unwrap();
    let mut machine = FakeMachine {
        scope: Some(scope),
        ..Default::default()
    };
    let stage = folder.join(".raatik-updates").join(REQUEST);
    let _ = install(&stage, &folder, lease, &mut machine);
    unreachable!("the process ends before");
}

/// The same with a process that really ends, after each replaced file.
#[test]
fn a_dead_process_leaves_what_the_recovery_needs() {
    for nth in 1..=NEW.len() {
        let mut update = Install::new(false);
        let folder = format!("{nth}|{}", update.folder.display());
        let status = helper("helper_dies_while_replacing", &folder)
            .wait_with_output()
            .unwrap()
            .status;
        assert_eq!(status.code(), Some(77));
        assert_ne!(update.files().get("data/app.so").unwrap(), "old data");
        update.machine.service_running = false;
        assert_eq!(update.recover(), UpdateError::InstallFailed);
        update.assert_old(&format!("dead after {nth}"));
        assert!(update.machine.service_running);
    }
}

#[test]
fn a_running_program_can_be_replaced_and_brought_back() {
    let mut update = Install::new(false);
    let program = update.folder.join("RaatikDesk.exe");
    let system = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32\\cmd.exe");
    // As the installed program: some Windows program that waits for its input.
    let stage = Stage::create(&update.folder, &uuid::Uuid::new_v4().to_string()).unwrap();
    fs::copy(&system, &program).unwrap();
    let mut running = Command::new(&program)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    assert!(
        fs::write(&program, "x").is_err(),
        "it cannot be overwritten"
    );
    let found = processes_of(&update.folder).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].pid, running.id());

    write_payload(&stage.path.join("payload"), NEW, "2027.0.2");
    let manifest = verify_payload(&stage.path.join("payload"), "2027.0.2").unwrap();
    prepare(
        &stage.path,
        &update.folder,
        &manifest,
        false,
        values("old"),
        values("new"),
    )
    .unwrap();
    let lease = try_acquire_install_lease(&update.scope()).unwrap();
    apply_verified_payload(&stage.path.join("payload"), &update.folder, &lease).unwrap();
    assert_eq!(fs::read_to_string(&program).unwrap(), NEW[0].1);
    assert!(running.try_wait().unwrap().is_none(), "it still runs");
    let error = roll_back(&stage.path, &update.folder, lease, &mut update.machine);
    assert_eq!(error, UpdateError::InstallFailed);
    assert_eq!(fs::read(&program).unwrap(), fs::read(&system).unwrap());
    // By handle, never by name.
    found[0].terminate().unwrap();
    assert!(found[0].wait(Duration::from_secs(5)));
    running.wait().unwrap();
}

#[test]
fn a_link_in_the_folder_is_not_followed() {
    let outside = TempDir::new();
    fs::write(outside.join("app.so"), "outside").unwrap();
    let update = Install::new(false);
    fs::remove_dir_all(update.folder.join("data")).unwrap();
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(
            update
                .folder
                .join("data")
                .to_string_lossy()
                .trim_start_matches(r"\\?\"),
        )
        .arg(outside.to_string_lossy().trim_start_matches(r"\\?\"))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let lease = try_acquire_install_lease(&update.scope()).unwrap();
    let payload = update.stage.path.join("payload");
    assert!(apply_verified_payload(&payload, &update.folder, &lease).is_err());
    assert_eq!(
        fs::read_to_string(outside.join("app.so")).unwrap(),
        "outside"
    );
    fs::remove_dir(update.folder.join("data")).unwrap();
}

#[test]
fn finished_stages_are_cleaned_and_unfinished_ones_kept() {
    let mut update = Install::new(false);
    assert_eq!(
        unfinished_stage(&update.folder),
        Some(update.stage.path.clone())
    );
    clean_finished_stages(&update.folder, &update.folder.join("none"));
    assert!(update.stage.path.join("transaction.json").exists());
    // A damaged record is not a finished one.
    let record = update.stage.path.join("transaction.json");
    let good = fs::read_to_string(&record).unwrap();
    fs::write(&record, good.replace("2027.0.2", "2027.0.9")).unwrap();
    assert!(Record::load(&update.stage.path).is_err());
    assert!(unfinished_stage(&update.folder).is_some());
    fs::write(&record, good).unwrap();

    assert_eq!(update.run(), Ok(()));
    assert_eq!(unfinished_stage(&update.folder), None);
    clean_finished_stages(&update.folder, &update.stage.path);
    assert!(record.exists(), "the backup stays until the next update");
    let path = update.stage.path.clone();
    let folder = update.folder.to_path_buf();
    drop(std::mem::replace(
        &mut update.stage,
        Stage::create(&folder, &uuid::Uuid::new_v4().to_string()).unwrap(),
    ));
    clean_finished_stages(&folder, &update.stage.path);
    assert!(!path.exists());
    update.assert_new();

    let attempts: Vec<bool> = (0..5)
        .map(|_| count_recovery_attempt(&update.stage.path))
        .collect();
    assert_eq!(attempts, [true, true, true, false, false]);
}

#[test]
fn an_installer_run_ends_the_interrupted_update() {
    let mut update = Install::new(false);
    faults::plan("replaced", 2, Fault::Kill);
    assert!(update.run().is_err());
    assert!(unfinished_stage(&update.folder).is_some());
    write_files(&update.folder, &[("RaatikDesk.exe", "installed by hand")]);
    forget_attempts(&update.folder);
    assert_eq!(unfinished_stage(&update.folder), None);
    assert_eq!(
        update.files().get("RaatikDesk.exe").unwrap(),
        "installed by hand"
    );
}

#[test]
fn an_attempt_without_a_backup_leaves_nothing() {
    let update = Install::new(false);
    let request = uuid::Uuid::new_v4().to_string();
    let stage = Stage::create(&update.folder, &request).unwrap();
    fs::write(stage.path.join("installer.exe"), "large").unwrap();
    let path = stage.path.clone();
    drop(stage);
    discard_unprepared(&update.folder, &request);
    assert!(!path.exists());
    // One with a backup stays, whatever its state.
    discard_unprepared(&update.folder, REQUEST);
    assert!(update.stage.path.join("transaction.json").exists());
}

// ---------------------------------------------------------------- the command line and the pipe

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string()).collect()
}

#[test]
fn the_worker_takes_identifiers_only() {
    let parsed = WorkerRequest::parse(&strings(&[REQUEST, "2027.0.2", "12", "34"])).unwrap();
    assert_eq!((parsed.initiator_pid, parsed.initiator_created), (12, 34));
    for bad in [
        &[REQUEST, "2027.0.2", "12"][..],
        &[REQUEST, "2027.0.2", "12", "34", "C:\\evil.exe"],
        &["..\\..\\x", "2027.0.2", "12", "34"],
        &[
            "{11111111-1111-4111-8111-111111111111}",
            "2027.0.2",
            "12",
            "34",
        ],
        &[
            "11111111-1111-1111-8111-111111111111",
            "2027.0.2",
            "12",
            "34",
        ],
        &[REQUEST, "2027.0.02", "12", "34"],
        &[REQUEST, "latest", "12", "34"],
        &[REQUEST, "2027.0.2", "-1", "34"],
    ] {
        assert!(WorkerRequest::parse(&strings(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn start_arguments_are_taken_out() {
    let pipe = pipe_name(REQUEST);
    let mut args = strings(&["app.exe", READY_PIPE_ARG, &pipe, REQUEST_ARG, REQUEST]);
    let start = take_start_arguments(&mut args);
    assert_eq!(
        args,
        ["app.exe"],
        "a plain start for the rest of the program"
    );
    assert_eq!(start.ready, Some((pipe, REQUEST.to_owned())));

    let mut args = strings(&["app.exe", RESULT_ARG, "rollback_failed", "--tray"]);
    let start = take_start_arguments(&mut args);
    assert_eq!(args, ["app.exe", "--tray"]);
    assert_eq!(start.result, Some(UpdateError::RollbackFailed));

    let mut args = strings(&[
        "app.exe",
        READY_PIPE_ARG,
        r"\\server\pipe\x",
        REQUEST_ARG,
        REQUEST,
    ]);
    assert_eq!(take_start_arguments(&mut args), StartArguments::default());
    let mut args = strings(&["app.exe", READY_PIPE_ARG]);
    assert_eq!(take_start_arguments(&mut args), StartArguments::default());
    assert_eq!(args, ["app.exe"]);
}

fn message(stage: &str, code: Option<&str>, version: &str) -> PipeMessage {
    PipeMessage {
        request_id: REQUEST.to_owned(),
        stage: stage.to_owned(),
        code: code.map(str::to_owned),
        version: version.to_owned(),
    }
}

fn pipe() -> (String, PipeServer) {
    let name = pipe_name(&uuid::Uuid::new_v4().to_string());
    let user = crate::platform::windows::current_process_user_sid_string().unwrap();
    let server = PipeServer::create(&name, &user).unwrap();
    (name, server)
}

#[test]
fn the_new_version_has_to_report_itself() {
    let this = || Process::open(std::process::id()).unwrap();
    let limit = Duration::from_secs(5);
    let report = |sent: Option<PipeMessage>| {
        let (name, mut server) = pipe();
        let client = std::thread::spawn(move || {
            let mut pipe = PipeClient::connect(&name, Some(std::process::id())).unwrap();
            if let Some(sent) = sent {
                pipe.send(&sent).unwrap();
            }
            std::thread::sleep(Duration::from_millis(300));
        });
        let result = wait_ready(&mut server, &this(), REQUEST, "2027.0.2", limit);
        client.join().unwrap();
        result
    };
    assert!(report(Some(message("ready", None, "2027.0.2"))).is_ok());
    assert!(report(Some(message("ready", None, "2027.0.1"))).is_err());
    assert!(report(Some(message("working", None, "2027.0.2"))).is_err());
    assert!(report(None).is_err());
    // Nobody at all.
    let (_name, mut server) = pipe();
    let short = Duration::from_millis(200);
    assert!(wait_ready(&mut server, &this(), REQUEST, "2027.0.2", short).is_err());
}

#[test]
fn a_stranger_on_the_pipe_is_refused() {
    let (folder, _scope) = gated_folder();
    let mut expected = helper("helper_holds_connection_lease", &folder.to_string_lossy());
    let program = Process::open(expected.id()).unwrap();
    let (name, server) = pipe();
    // The name is taken: nobody can put a second server under it.
    let user = crate::platform::windows::current_process_user_sid_string().unwrap();
    assert!(PipeServer::create(&name, &user).is_err());
    // A client that expects another server leaves.
    assert!(PipeClient::connect(&name, Some(expected.id())).is_err());
    // A fresh pipe: on the first one that client's closed connection still waits.
    drop(server);
    let (name, mut server) = pipe();
    let stranger = std::thread::spawn(move || {
        for _ in 0..20 {
            if let Ok(mut pipe) = PipeClient::connect(&name, None) {
                let _ = pipe.send(&message("ready", None, "2027.0.2"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    let limit = Duration::from_millis(1500);
    assert!(wait_ready(&mut server, &program, REQUEST, "2027.0.2", limit).is_err());
    stranger.join().unwrap();
    expected.kill().unwrap();
    expected.wait().unwrap();
}

#[test]
fn the_window_follows_the_worker() {
    let run = |messages: Vec<PipeMessage>| {
        let (name, mut server) = pipe();
        let client = std::thread::spawn(move || {
            let mut pipe = PipeClient::connect(&name, None).unwrap();
            for message in &messages {
                pipe.send(message).unwrap();
            }
            std::thread::sleep(Duration::from_millis(300));
        });
        let closed = AtomicUsize::new(0);
        let worker = Process::open(std::process::id()).unwrap();
        let result = follow(&mut server, &worker, REQUEST, || {
            closed.fetch_add(1, Ordering::SeqCst);
        });
        client.join().unwrap();
        (result, closed.load(Ordering::SeqCst))
    };
    let failed = message("failed", Some("active_connections"), "2027.0.2");
    let (result, closed) = run(vec![message("working", None, "2027.0.2"), failed.clone()]);
    assert_eq!((result, closed), (Err(UpdateError::ActiveConnections), 0));
    let (result, closed) = run(vec![
        message("stopping", None, "2027.0.2"),
        message("closing", None, "2027.0.2"),
        message("failed", Some("nonsense"), "2027.0.2"),
    ]);
    assert_eq!((result, closed), (Err(UpdateError::InstallFailed), 1));
    // Another request's message changes nothing.
    let mut other = message("failed", Some("tls"), "2027.0.2");
    other.request_id = String::new();
    let (result, _) = run(vec![other, failed]);
    assert_eq!(result, Err(UpdateError::ActiveConnections));
}

#[test]
fn a_dead_worker_is_noticed_and_a_long_message_dropped() {
    let (folder, _scope) = gated_folder();
    let mut child = helper("helper_holds_connection_lease", &folder.to_string_lossy());
    let worker = Process::open(child.id()).unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(worker.wait(Duration::from_secs(5)));

    let (name, mut server) = pipe();
    let this = Process::open(std::process::id()).unwrap();
    let client = std::thread::spawn(move || {
        let mut pipe = PipeClient::connect(&name, None).unwrap();
        assert!(pipe
            .send(&message(&"x".repeat(MAX_PIPE_MESSAGE), None, "1.2.3"))
            .is_err());
        drop(pipe);
    });
    server.accept(&this, Duration::from_secs(5)).unwrap();
    client.join().unwrap();
    assert_eq!(server.read(Duration::from_secs(5)), PipeRead::Closed);
}

// ---------------------------------------------------------------- Windows

#[test]
fn version_values_are_written_and_removed() {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let name = format!(
        "Software\\RaatikUpdateTest-{}",
        uuid::Uuid::new_v4().simple()
    );
    let (key, _) = root.create_subkey(&name).unwrap();
    key.set_value("DisplayVersion", &"2027.0.1").unwrap();
    key.set_value("VersionMajor", &2027u32).unwrap();
    key.set_value("Other", &"kept").unwrap();
    let mut wanted = values("new");
    wanted.insert("VersionMajor".to_owned(), None);
    let old = read_values(&key, &wanted).unwrap();
    write_values(&key, &wanted).unwrap();
    let changed = read_values(&key, &wanted).unwrap();
    write_values(&key, &old).unwrap();
    let display: String = key.get_value("DisplayVersion").unwrap();
    let major: u32 = key.get_value("VersionMajor").unwrap();
    let other: String = key.get_value("Other").unwrap();
    let date = key.get_raw_value("BuildDate");
    root.delete_subkey_all(&name).unwrap();
    assert_eq!(changed, wanted);
    assert_eq!(
        (display.as_str(), major, other.as_str()),
        ("2027.0.1", 2027, "kept")
    );
    assert!(date.is_err(), "it did not exist before");
}

#[test]
fn paths_are_compared_as_windows_does() {
    let same = |a: &str, b: &str| same_path(Path::new(a), Path::new(b));
    assert!(same(r"\\?\C:\A\b.exe", r"c:\a\B.exe"));
    assert!(!same(r"C:\A\b.exe", r"C:\A\c.exe"));
    let inside = |a: &str, b: &str| is_inside(Path::new(a), Path::new(b));
    assert!(inside(
        r"C:\Program Files\X\a.exe",
        r"\\?\c:\program files\x"
    ));
    assert!(!inside(r"C:\Program Files\X2\a.exe", r"C:\Program Files\X"));
    assert!(!inside(r"C:\Program Files\X", r"C:\Program Files\X"));
}

#[test]
fn the_user_who_asked_is_identified() {
    let exe = std::env::current_exe().unwrap();
    let created = current_process_creation_time().unwrap();
    let initiator = Initiator::open(std::process::id(), created, &exe).unwrap();
    assert_eq!(
        initiator.sid,
        crate::platform::windows::current_process_user_sid_string().unwrap()
    );
    // The folder `Config::path` uses for this user; compared without asking `Config`.
    let expected = hbb_common::directories_next::BaseDirs::new().unwrap();
    assert!(same_path(
        &initiator.roaming_folder().unwrap(),
        expected.config_dir()
    ));
    assert!(Initiator::open(std::process::id(), created + 1, &exe).is_err());
    let other = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32\\cmd.exe");
    assert!(Initiator::open(std::process::id(), created, &other).is_err());
}

#[test]
fn an_unknown_service_is_not_registered() {
    let name = format!("RaatikUpdateTest{}", uuid::Uuid::new_v4().simple());
    assert_eq!(
        service_presence(&name).unwrap(),
        ServicePresence::NotRegistered
    );
    assert!(stop_service(&name, Duration::from_secs(1)).is_ok());
}
