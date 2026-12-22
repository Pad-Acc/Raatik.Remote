//! RaatikDesk's own updates: trusted metadata, the verified download and the state shown to the
//! user (UP-C03, UP-C04). It lives in the main window's process and installs nothing itself:
//! `apply` hands over to the elevated worker in `update_install`.
//!
//! The download address carries a token and the redirect a presigned query. Neither may reach a
//! log: errors are logged through `redacted`, addresses only by host.

use super::update_platform as platform;
use hbb_common::{
    bail,
    chrono::{DateTime, Utc},
    log,
    proxy::{Proxy, ProxyScheme},
    tokio, ResultType,
};
use reqwest::{redirect::Policy, Client, Response, StatusCode, Url};
use serde_derive::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fmt,
    fs::File,
    io::{self, Write},
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock,
    },
    time::Duration,
};

const APP_ID: &str = "RaatikDesk";
const PLATFORM: &str = "windows-x86_64";
const API: &str = "https://api.raatik.com/api/Updates/raatikdesk";
const DOWNLOAD_HOST: &str = "drive.raatik.com";
const DOWNLOAD_FOLDER: [&str; 2] = ["download-private", "raatikdesk-updates"];
const MAX_URL: usize = 2048;
const MAX_ARTIFACT: u64 = 2_147_483_648;
const MAX_METADATA: usize = 64 * 1024;
const MAX_REDIRECTS: usize = 3;
const MAX_CLOCK_SKEW: Duration = Duration::from_secs(5 * 60);
const CHECK_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;
pub const LAST_CHECK_KEY: &str = "raatik-update-last-check-utc-ms";
pub const KNOWN_RELEASE_KEY: &str = "raatik-update-known-release";
const CACHE: &str = "updates/v1";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const METADATA_TIMEOUT: Duration = Duration::from_secs(20);
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const OPEN_ATTEMPTS: u32 = 10;
const OPEN_PAUSE: Duration = Duration::from_millis(200);
const BLOCKED_POLL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateError {
    Network,
    Tls,
    InvalidMetadata,
    NotNewer,
    DownloadFailed,
    HashMismatch,
    Busy,
    ActiveConnections,
    StateUnknown,
    InvalidToken,
    UacDenied,
    InstallFailed,
    RollbackFailed,
    UnsupportedInstallation,
}

impl UpdateError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Tls => "tls",
            Self::InvalidMetadata => "invalid_metadata",
            Self::NotNewer => "not_newer",
            Self::DownloadFailed => "download_failed",
            Self::HashMismatch => "hash_mismatch",
            Self::Busy => "busy",
            Self::ActiveConnections => "active_connections",
            Self::StateUnknown => "state_unknown",
            Self::InvalidToken => "invalid_token",
            Self::UacDenied => "uac_denied",
            Self::InstallFailed => "install_failed",
            Self::RollbackFailed => "rollback_failed",
            Self::UnsupportedInstallation => "unsupported_installation",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(code.to_owned())).ok()
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for UpdateError {}

// ---------------------------------------------------------------- versions and metadata

pub type Version = (i32, i32, i32);

/// `X.Y.Z` without leading zeros, the only form the server publishes.
pub fn parse_version(text: &str) -> Option<Version> {
    let version = parse_version_leniently(text)?;
    (format!("{}.{}.{}", version.0, version.1, version.2) == text).then_some(version)
}

/// An old build may carry leading zeros (`2026.10.03`): read by value, for comparison only.
pub fn parse_version_leniently(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|part| {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse::<i32>().ok()
    });
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version_leniently(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMetadata {
    pub schema: i32,
    pub app_id: String,
    pub platform: String,
    pub version: String,
    pub release_date: String,
    pub download_url: String,
    pub size_bytes: u64,
    pub sha256: String,
}

// The address holds the download token, so it must not appear in a debug print either.
impl fmt::Debug for ReleaseMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReleaseMetadata")
            .field("version", &self.version)
            .field("size_bytes", &self.size_bytes)
            .field("sha256", &self.sha256)
            .finish_non_exhaustive()
    }
}

impl ReleaseMetadata {
    pub fn parse(body: &[u8], now: DateTime<Utc>) -> Result<Self, UpdateError> {
        Self::read(body, now).map_err(|problem| {
            log::warn!("release metadata refused: {problem}");
            UpdateError::InvalidMetadata
        })
    }

    /// The error names what is wrong and holds nothing of the text itself.
    fn read(body: &[u8], now: DateTime<Utc>) -> Result<Self, &'static str> {
        if body.len() > MAX_METADATA {
            return Err("length");
        }
        let metadata: Self = serde_json::from_slice(body).map_err(|_| "JSON")?;
        metadata.problem(now).map_or(Ok(metadata), Err)
    }

    fn problem(&self, now: DateTime<Utc>) -> Option<&'static str> {
        if self.schema != 1 {
            return Some("schema");
        }
        if self.app_id != APP_ID {
            return Some("appId");
        }
        if self.platform != PLATFORM {
            return Some("platform");
        }
        if parse_version(&self.version).is_none() {
            return Some("version");
        }
        if self.size_bytes == 0 || self.size_bytes > MAX_ARTIFACT {
            return Some("sizeBytes");
        }
        let is_hash = self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        if !is_hash {
            return Some("sha256");
        }
        match self.released_at() {
            Some(at) if at <= now + MAX_CLOCK_SKEW => {}
            _ => return Some("releaseDate"),
        }
        if !is_download_url(&self.download_url) {
            return Some("downloadUrl");
        }
        None
    }

    pub fn released_at(&self) -> Option<DateTime<Utc>> {
        let at = DateTime::parse_from_rfc3339(&self.release_date).ok()?;
        (at.offset().local_minus_utc() == 0).then(|| at.with_timezone(&Utc))
    }

    /// The only name a downloaded file is ever stored under.
    pub fn file_name(&self) -> String {
        format!("RaatikDesk-{}-install.exe", self.version)
    }

    pub fn cache_folder(&self, root: &Path) -> PathBuf {
        root.join(&self.version).join(&self.sha256)
    }

    pub fn cache_file(&self, root: &Path) -> PathBuf {
        self.cache_folder(root).join(self.file_name())
    }
}

fn is_download_url(text: &str) -> bool {
    if text.len() > MAX_URL || !text.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return false;
    }
    let Ok(url) = Url::parse(text) else {
        return false;
    };
    if url.scheme() != "https"
        || url.host_str() != Some(DOWNLOAD_HOST)
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    // Checked as written: `Url` has already resolved `..` in its own copy of the path.
    let Some((path, query)) = text
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(_, rest)| rest.split_once('?'))
    else {
        return false;
    };
    let Some(segments) = path
        .split('/')
        .map(decode_segment)
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let in_folder = segments.len() > DOWNLOAD_FOLDER.len()
        && segments.iter().zip(DOWNLOAD_FOLDER).all(|(a, b)| a == b);
    let one_token = !query.contains('&')
        && query
            .strip_prefix("token=")
            .is_some_and(|token| !token.is_empty());
    in_folder && one_token
}

/// One path segment, percent-decoded once. Refused when empty, when it would climb, or when a
/// separator or a second round of encoding hides in it.
fn decode_segment(segment: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(segment.len());
    let mut rest = segment.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'%' {
            let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = tail.get(2..)?;
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    let refused = text.is_empty()
        || text == "."
        || text == ".."
        || text.contains(['/', '\\', '%'])
        || text.chars().any(char::is_control);
    (!refused).then_some(text)
}

// ---------------------------------------------------------------- network

/// Private, loopback, link-local, unspecified and multicast addresses. Nothing else: VPN
/// clients answer every name with 198.18.0.0/15, which has to work.
pub fn is_forbidden_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_multicast()
        }
        IpAddr::V6(ip) => {
            if let Some(ip) = ip.to_ipv4_mapped() {
                return is_forbidden_address(IpAddr::V4(ip));
            }
            let first = ip.segments()[0];
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || first & 0xfe00 == 0xfc00
                || first & 0xffc0 == 0xfe80
        }
    }
}

type Lookup = Arc<dyn Fn(&str) -> io::Result<Vec<SocketAddr>> + Send + Sync>;

/// How the network is reached. Tests replace the name lookup and the address rule, and speak to a
/// server without TLS; every other rule is the one users get.
#[derive(Clone)]
pub struct Network {
    pub lookup: Lookup,
    pub forbidden: fn(IpAddr) -> bool,
    pub proxy: Option<hbb_common::config::Socks5Server>,
    /// The addresses stay `https` for every check; only the wire is plain.
    #[cfg(test)]
    pub plain_wire: bool,
}

impl Network {
    pub fn system(proxy: Option<hbb_common::config::Socks5Server>) -> Self {
        Self {
            // Port 0: the port of the address being opened is used.
            lookup: Arc::new(|host| Ok((host, 0).to_socket_addrs()?.collect())),
            forbidden: is_forbidden_address,
            proxy,
            #[cfg(test)]
            plain_wire: false,
        }
    }

    fn is_plain_wire(&self) -> bool {
        #[cfg(test)]
        return self.plain_wire;
        #[cfg(not(test))]
        false
    }

    fn allowed(&self, host: &str) -> io::Result<Vec<SocketAddr>> {
        let mut addresses = (self.lookup)(host)?;
        addresses.retain(|address| !(self.forbidden)(address.ip()));
        if addresses.is_empty() {
            return Err(io::Error::other(ForbiddenAddress));
        }
        Ok(addresses)
    }

    fn client(&self, native_tls: bool) -> ResultType<Client> {
        let mut builder = Client::builder()
            .user_agent(user_agent())
            .redirect(Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(IDLE_TIMEOUT)
            .https_only(!self.is_plain_wire())
            // The declared size and hash are those of the bytes sent.
            .no_gzip()
            .no_zstd()
            // As in `http_client`: only the proxy set in the app is used.
            .no_proxy()
            .dns_resolver(Arc::new(CheckedResolver(self.clone())));
        builder = if native_tls {
            builder.use_native_tls()
        } else {
            builder.use_rustls_tls()
        };
        // A broken proxy setting is an error, never a reason to go around the proxy.
        if let Some(conf) = &self.proxy {
            let proxy = Proxy::from_conf(conf, None)?;
            let address = match &proxy.intercept {
                ProxyScheme::Http { host, .. } => format!("http://{host}"),
                ProxyScheme::Https { host, .. } => format!("https://{host}"),
                ProxyScheme::Socks5 { addr, .. } => format!("socks5://{addr}"),
            };
            let mut setting = reqwest::Proxy::all(address)?;
            if let Some(auth) = proxy.intercept.maybe_auth() {
                if !auth.username().is_empty() && !auth.password().is_empty() {
                    setting = setting.basic_auth(auth.username(), auth.password());
                }
            }
            builder = builder.proxy(setting);
        }
        Ok(builder.build()?)
    }

    fn proxy_host(&self) -> Option<String> {
        let proxy = &self.proxy.as_ref()?.proxy;
        let address = if proxy.contains("://") {
            proxy.clone()
        } else {
            format!("socks5://{proxy}")
        };
        Url::parse(&address).ok()?.host_str().map(str::to_owned)
    }

    /// Refuses an address before it is opened. A direct connection then goes only to addresses
    /// that `CheckedResolver` lets through. Behind a proxy the name is resolved over there, so
    /// it is refused here only when this computer knows it as a forbidden one.
    async fn check_target(&self, url: &Url) -> Result<(), UpdateError> {
        if url.scheme() != "https" {
            log::warn!("update server sent an address without https");
            return Err(UpdateError::DownloadFailed);
        }
        let Some(host) = url.host_str() else {
            return Err(UpdateError::DownloadFailed);
        };
        let literal = host.trim_start_matches('[').trim_end_matches(']');
        if let Ok(address) = literal.parse::<IpAddr>() {
            if (self.forbidden)(address) {
                log::warn!("update server sent a forbidden address");
                return Err(UpdateError::DownloadFailed);
            }
            return Ok(());
        }
        if self.proxy.is_some() {
            let (network, host) = (self.clone(), host.to_owned());
            let checked = tokio::task::spawn_blocking(move || network.allowed(&host)).await;
            if matches!(&checked, Ok(Err(err)) if is_forbidden(err)) {
                return Err(UpdateError::Network);
            }
        }
        Ok(())
    }

    async fn get(&self, url: &Url) -> Result<Response, UpdateError> {
        self.check_target(url).await?;
        let mut target = url.clone();
        if self.is_plain_wire() {
            target.set_scheme("http").ok();
        }
        let mut result = Err(UpdateError::Network);
        // rustls first, as everywhere in the app; Windows' own TLS knows certificates that a
        // company added. Both check the certificate and the host name.
        for native_tls in [false, true] {
            let client = self.client(native_tls).map_err(|err| {
                log::warn!("cannot prepare the update connection: {}", redacted(&err));
                UpdateError::Network
            })?;
            match client.get(target.clone()).send().await {
                Ok(response) => return Ok(response),
                Err(err) => {
                    let err = err.without_url();
                    let error = if is_tls_error(&err) {
                        UpdateError::Tls
                    } else {
                        UpdateError::Network
                    };
                    log::warn!(
                        "no answer from {}: {}",
                        url.host_str().unwrap_or_default(),
                        redacted(&err.into())
                    );
                    result = Err(error);
                    if error != UpdateError::Tls {
                        break;
                    }
                }
            }
        }
        result
    }

    /// Follows up to three redirects by hand, checking every address. Each request is a new one:
    /// nothing of the first address, its token included, goes to the next host.
    async fn open(&self, url: &str, same_origin: bool) -> Result<Response, UpdateError> {
        let mut url = Url::parse(url).map_err(|_| UpdateError::InvalidMetadata)?;
        for _ in 0..=MAX_REDIRECTS {
            let response = self.get(&url).await?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            let next = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| url.join(value).ok())
                .ok_or(UpdateError::DownloadFailed)?;
            if same_origin && next.origin() != url.origin() {
                log::warn!("release metadata may not come from another server");
                return Err(UpdateError::InvalidMetadata);
            }
            if !next.username().is_empty() || next.password().is_some() {
                return Err(UpdateError::DownloadFailed);
            }
            url = next;
        }
        log::warn!("too many redirects from the update server");
        Err(UpdateError::DownloadFailed)
    }

    /// `None`: the server has no such release.
    async fn metadata(
        &self,
        path: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<ReleaseMetadata>, UpdateError> {
        let fetch = async {
            let mut response = self.open(&format!("{API}/{path}"), true).await?;
            let status = response.status();
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|err| {
                log::warn!("release metadata: {}", redacted(&err.without_url().into()));
                UpdateError::Network
            })? {
                if body.len() + chunk.len() > MAX_METADATA {
                    log::warn!("release metadata is too long");
                    return Err(UpdateError::InvalidMetadata);
                }
                body.extend_from_slice(&chunk);
            }
            match status {
                StatusCode::OK => ReleaseMetadata::parse(&body, now).map(Some),
                StatusCode::NOT_FOUND if is_release_not_found(&body) => Ok(None),
                _ => {
                    log::warn!("release metadata: the server answered {status}");
                    Err(UpdateError::Network)
                }
            }
        };
        tokio::time::timeout(METADATA_TIMEOUT, fetch)
            .await
            .unwrap_or(Err(UpdateError::Network))
    }

    pub async fn latest(&self, now: DateTime<Utc>) -> Result<Option<ReleaseMetadata>, UpdateError> {
        self.metadata("latest", now).await
    }

    /// `version` must be a parsed one: it becomes part of the address.
    pub async fn exact(
        &self,
        version: &str,
        now: DateTime<Utc>,
    ) -> Result<ReleaseMetadata, UpdateError> {
        if parse_version(version).is_none() {
            return Err(UpdateError::InvalidMetadata);
        }
        match self.metadata(&format!("versions/{version}"), now).await? {
            Some(metadata) if metadata.version == version => Ok(metadata),
            _ => Err(UpdateError::InvalidMetadata),
        }
    }

    /// Streams the file into `output` and proves its size and hash.
    async fn download(
        &self,
        metadata: &ReleaseMetadata,
        output: &mut File,
        progress: impl Fn(u64),
    ) -> Result<(), UpdateError> {
        let mut response = self.open(&metadata.download_url, false).await?;
        if response.status() != StatusCode::OK {
            log::warn!("update download: the server answered {}", response.status());
            return Err(UpdateError::DownloadFailed);
        }
        if response
            .content_length()
            .is_some_and(|length| length != metadata.size_bytes)
        {
            log::warn!("update download: the size differs from the metadata");
            return Err(UpdateError::DownloadFailed);
        }
        let mut hasher = Sha256::new();
        let mut received = 0u64;
        while let Some(chunk) = response.chunk().await.map_err(|err| {
            log::warn!("update download: {}", redacted(&err.without_url().into()));
            UpdateError::DownloadFailed
        })? {
            received += chunk.len() as u64;
            if received > metadata.size_bytes {
                log::warn!("update download: more bytes than declared");
                return Err(UpdateError::DownloadFailed);
            }
            output.write_all(&chunk).map_err(storage_error)?;
            hasher.update(&chunk);
            progress(received);
        }
        if received != metadata.size_bytes {
            log::warn!("update download ended after {received} bytes");
            return Err(UpdateError::DownloadFailed);
        }
        if hex(&hasher.finalize()) != metadata.sha256 {
            log::warn!("update download: wrong hash");
            return Err(UpdateError::HashMismatch);
        }
        output.sync_all().map_err(storage_error)
    }
}

#[derive(Debug)]
struct ForbiddenAddress;

impl fmt::Display for ForbiddenAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the name leads to a private address")
    }
}

impl std::error::Error for ForbiddenAddress {}

fn is_forbidden(err: &io::Error) -> bool {
    err.get_ref()
        .is_some_and(|err| err.is::<ForbiddenAddress>())
}

/// The connection is made to the very addresses checked here, so a second lookup with another
/// answer has no effect. The proxy's own name is the user's choice and may be local.
struct CheckedResolver(Network);

impl reqwest::dns::Resolve for CheckedResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let network = self.0.clone();
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let addresses = tokio::task::spawn_blocking(move || {
                if network.proxy_host().as_deref() == Some(host.as_str()) {
                    (network.lookup)(&host)
                } else {
                    network.allowed(&host)
                }
            })
            .await??;
            Ok(Box::new(addresses.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// The production firewall answers 429 to agents that look like tools, so this is fixed.
pub fn user_agent() -> String {
    let (major, minor, patch) = parse_version_leniently(crate::VERSION).unwrap_or_default();
    format!("RaatikDesk/{major}.{minor}.{patch}")
}

fn is_release_not_found(body: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(body)
        .is_ok_and(|value| value["code"] == "release_not_found")
}

/// The causes of an error, without any address query that a cause may quote.
fn redacted(err: &hbb_common::anyhow::Error) -> String {
    let text: Vec<String> = err.chain().map(|cause| cause.to_string()).collect();
    redact(&text.join(": "))
}

pub fn redact(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut in_query = false;
    for c in text.chars() {
        if in_query && (c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '>')) {
            in_query = false;
        }
        if !in_query {
            clean.push(c);
        }
        if c == '?' {
            in_query = true;
        }
    }
    clean
}

fn is_tls_error(err: &reqwest::Error) -> bool {
    let mut cause: Option<&dyn std::error::Error> = std::error::Error::source(err);
    while let Some(err) = cause {
        let text = err.to_string().to_lowercase();
        if ["certificate", "tls", "ssl", "handshake"]
            .iter()
            .any(|word| text.contains(word))
        {
            return true;
        }
        cause = err.source();
    }
    false
}

fn storage_error(err: io::Error) -> UpdateError {
    log::warn!("cannot store the update: {err}");
    UpdateError::DownloadFailed
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Runs network work on a thread of its own, so a caller inside a runtime does no harm.
pub fn run_async<T, F>(work: impl FnOnce() -> F + Send + 'static) -> Result<T, UpdateError>
where
    T: Send + 'static,
    F: std::future::Future<Output = Result<T, UpdateError>>,
{
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| {
                log::error!("no runtime for the update: {err}");
                UpdateError::Network
            })?;
        runtime.block_on(work())
    })
    .join()
    .unwrap_or(Err(UpdateError::Network))
}

// ---------------------------------------------------------------- the file on disk

/// These variables of the user's environment add certificates to rustls, and the elevated worker
/// inherits them.
pub fn ignore_certificate_overrides() {
    for name in ["SSL_CERT_FILE", "SSL_CERT_DIR"] {
        std::env::remove_var(name);
    }
}

/// Removes the downloads of versions that are installed or older.
fn remove_old_downloads(root: &Path, current: &str) {
    if !is_plain_folder(root) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if parse_version(&name).is_none() || is_newer(&name, current) {
            continue;
        }
        if is_plain_folder(&entry.path()) {
            if let Err(err) = std::fs::remove_dir_all(entry.path()) {
                log::info!("the old download {name} stays for now: {err}");
            }
        }
    }
}

/// `true` when the open file has exactly the declared size and hash.
pub fn file_matches(file: &mut File, size: u64, sha256: &str) -> bool {
    use std::io::Seek;
    let matches = file.metadata().is_ok_and(|meta| meta.len() == size)
        && file.rewind().is_ok()
        && crate::update_hash::sha256_reader_hex(file).is_ok_and(|hash| hash == sha256);
    matches && file.rewind().is_ok()
}

fn is_plain_folder(path: &Path) -> bool {
    path.is_dir() && platform::is_reparse_point(path).is_ok_and(|link| !link)
}

/// `updates/v1/<version>/<sha>`, readable and writable by this user, SYSTEM and administrators
/// only, with no link on the way.
fn prepare_cache(root: &Path, metadata: &ReleaseMetadata) -> ResultType<PathBuf> {
    let user = crate::platform::windows::current_process_user_sid_string()?;
    std::fs::create_dir_all(root)?;
    let parent = root.parent().unwrap_or(root);
    if !is_plain_folder(parent) || !is_plain_folder(root) {
        bail!("the update folder is a link");
    }
    platform::protect_dir(
        root,
        &format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{user})"),
    )?;
    let folder = metadata.cache_folder(root);
    std::fs::create_dir_all(&folder)?;
    if !is_plain_folder(&root.join(&metadata.version)) || !is_plain_folder(&folder) {
        bail!("the update folder is a link");
    }
    Ok(folder)
}

/// Keeps a bad file away from the name that is ever started.
fn quarantine(path: &Path) {
    let invalid = path.with_extension("exe.invalid");
    std::fs::remove_file(&invalid).ok();
    if let Err(err) = std::fs::rename(path, &invalid) {
        log::warn!("cannot set the invalid update aside: {err}");
        std::fs::remove_file(path).ok();
    }
}

/// A finished download, hashed through the very handle that is kept. No program can change,
/// rename or delete the file while this lives.
struct Artifact {
    file: File,
}

impl Artifact {
    /// `Ok(None)`: there is none yet. An invalid file is set aside.
    fn open(path: &Path, metadata: &ReleaseMetadata) -> Result<Option<Self>, UpdateError> {
        if std::fs::symlink_metadata(path).is_err() {
            return Ok(None);
        }
        if platform::is_reparse_point(path).unwrap_or(true) {
            quarantine(path);
            return Err(UpdateError::HashMismatch);
        }
        // A virus scanner may hold a new file for a moment.
        let mut attempt = 1;
        let mut file = loop {
            match platform::open_locked(path) {
                Ok(file) => break file,
                Err(err) if attempt == OPEN_ATTEMPTS => {
                    log::warn!("cannot open the downloaded update: {err}");
                    return Err(UpdateError::DownloadFailed);
                }
                Err(_) => attempt += 1,
            }
            std::thread::sleep(OPEN_PAUSE);
        };
        if file_matches(&mut file, metadata.size_bytes, &metadata.sha256) {
            return Ok(Some(Self { file }));
        }
        drop(file);
        quarantine(path);
        Err(UpdateError::HashMismatch)
    }

    fn is_sound(&mut self, metadata: &ReleaseMetadata) -> bool {
        file_matches(&mut self.file, metadata.size_bytes, &metadata.sha256)
    }
}

/// One download at a time for this user, whichever window asked.
pub(super) fn lock_downloads(root: &Path) -> Result<File, UpdateError> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{LockFileEx, LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY},
        System::IO::OVERLAPPED,
    };
    let open = || -> io::Result<File> {
        std::fs::create_dir_all(root)?;
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(root.join("download.lock"))
    };
    let file = open().map_err(storage_error)?;
    let mut overlapped = OVERLAPPED::default();
    unsafe {
        LockFileEx(
            HANDLE(file.as_raw_handle()),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            None,
            1,
            0,
            &mut overlapped,
        )
    }
    .map_err(|_| UpdateError::Busy)?;
    Ok(file)
}

// ---------------------------------------------------------------- the state

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdatePhase {
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Ready,
    Blocked,
    Applying,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallationKind {
    Installed,
    Msi,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub state: UpdatePhase,
    pub metadata: Option<ReleaseMetadata>,
    pub received_bytes: u64,
    pub install_token: Option<String>,
    pub error_code: Option<UpdateError>,
    pub installation_kind: InstallationKind,
}

impl UpdateState {
    fn new(state: UpdatePhase, kind: InstallationKind) -> Self {
        Self {
            state,
            metadata: None,
            received_bytes: 0,
            install_token: None,
            error_code: None,
            installation_kind: kind,
        }
    }

    fn is_busy(&self) -> bool {
        matches!(
            self.state,
            UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::Applying
        )
    }

    /// For the user interface, without the address: it holds the download token.
    pub fn to_json(&self) -> String {
        let Ok(mut state) = serde_json::to_value(self) else {
            return String::new();
        };
        if let Some(metadata) = state["metadata"].as_object_mut() {
            metadata.remove("downloadUrl");
        }
        state.to_string()
    }
}

/// The hand-over to the elevated worker.
pub trait Installer: Send + Sync {
    /// Is any session active? Changes nothing.
    fn preflight(&self) -> Result<(), UpdateError>;
    /// Starts the worker and follows it. On success this process is closed by the worker, so
    /// it returns only when the installation did not take place.
    fn run(&self, version: &str) -> Result<(), UpdateError>;
}

/// Everything the service takes from outside.
pub struct Environment {
    pub root: PathBuf,
    pub current_version: String,
    pub installation_kind: InstallationKind,
    pub network: Box<dyn Fn() -> Network + Send + Sync>,
    pub now: Box<dyn Fn() -> DateTime<Utc> + Send + Sync>,
    pub last_check: Box<dyn Fn() -> Option<i64> + Send + Sync>,
    pub set_last_check: Box<dyn Fn(i64) + Send + Sync>,
    /// The JSON of the newer version that the last successful check found, or nothing. It holds
    /// the download token: never log it.
    pub known_release: Box<dyn Fn() -> String + Send + Sync>,
    pub set_known_release: Box<dyn Fn(String) + Send + Sync>,
    pub installer: Box<dyn Installer>,
}

struct Shared {
    state: UpdateState,
    artifact: Option<Artifact>,
    /// A thread of `watch_blocked` is running.
    watched: bool,
}

struct Inner {
    env: Environment,
    shared: Mutex<Shared>,
    cancel: AtomicBool,
    cancelled: tokio::sync::Notify,
}

#[derive(Clone)]
pub struct UpdateService {
    inner: Arc<Inner>,
}

impl UpdateService {
    pub fn new(env: Environment) -> Self {
        let state = UpdateState::new(UpdatePhase::Idle, env.installation_kind);
        Self {
            inner: Arc::new(Inner {
                env,
                shared: Mutex::new(Shared {
                    state,
                    artifact: None,
                    watched: false,
                }),
                cancel: AtomicBool::new(false),
                cancelled: tokio::sync::Notify::new(),
            }),
        }
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.inner
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn phase(&self, phase: UpdatePhase) -> UpdateState {
        UpdateState::new(phase, self.inner.env.installation_kind)
    }

    pub fn state(&self) -> UpdateState {
        self.shared().state.clone()
    }

    /// The last installation ended with this error, after which the old version was started.
    pub fn report_previous(&self, error: UpdateError) {
        let mut shared = self.shared();
        if shared.state.state == UpdatePhase::Idle {
            shared.state = self.phase(UpdatePhase::Error);
            shared.state.error_code = Some(error);
        }
    }

    /// Looks for a newer version and returns when the answer is there. `force`: the user asked;
    /// otherwise at most one successful check in 24 hours.
    pub fn check(&self, force: bool) -> Result<UpdateState, UpdateError> {
        let env = &self.inner.env;
        let now = (env.now)();
        let before = {
            let mut shared = self.shared();
            if shared.state.is_busy() {
                return Err(UpdateError::Busy);
            }
            if !force && !is_check_due(now.timestamp_millis(), (env.last_check)()) {
                // What the last check found, for a program that was started again since.
                if shared.state.state == UpdatePhase::Idle {
                    if let Some(known) = self.known_release(now) {
                        shared.state = UpdateState {
                            metadata: Some(known),
                            ..self.phase(UpdatePhase::Available)
                        };
                    }
                }
                return Ok(shared.state.clone());
            }
            let checking = self.phase(UpdatePhase::Checking);
            std::mem::replace(&mut shared.state, checking)
        };
        let network = (env.network)();
        let result = run_async(move || async move { network.latest(now).await })
            .map(|latest| latest.filter(|it| is_newer(&it.version, &env.current_version)));
        if let Ok(newer) = &result {
            (env.set_last_check)(now.timestamp_millis());
            (env.set_known_release)(
                newer
                    .as_ref()
                    .and_then(|newer| serde_json::to_string(newer).ok())
                    .unwrap_or_default(),
            );
            remove_old_downloads(&env.root, &env.current_version);
        }
        let mut shared = self.shared();
        let was_ready = matches!(before.state, UpdatePhase::Ready | UpdatePhase::Blocked);
        shared.state = match result {
            // A version that is shown, or its finished file, stays; only the reason is added.
            Err(error) if before.metadata.is_some() => UpdateState {
                error_code: Some(error),
                ..before
            },
            Err(error) => UpdateState {
                error_code: Some(error),
                ..self.phase(UpdatePhase::Error)
            },
            Ok(Some(latest)) => {
                if was_ready && before.metadata.as_ref() == Some(&latest) {
                    before
                } else {
                    shared.artifact = None;
                    UpdateState {
                        metadata: Some(latest),
                        ..self.phase(UpdatePhase::Available)
                    }
                }
            }
            Ok(None) => {
                shared.artifact = None;
                self.phase(UpdatePhase::Current)
            }
        };
        let state = shared.state.clone();
        drop(shared);
        // A blocked state that came back needs its watcher again.
        self.watch_blocked(&state);
        Ok(state)
    }

    /// The newer version that an earlier check stored. Anything wrong with it means: none.
    fn known_release(&self, now: DateTime<Utc>) -> Option<ReleaseMetadata> {
        let env = &self.inner.env;
        ReleaseMetadata::read((env.known_release)().as_bytes(), now)
            .ok()
            .filter(|known| is_newer(&known.version, &env.current_version))
    }

    /// Starts the download the user asked for and returns at once.
    pub fn download(&self, version: String) -> Result<UpdateState, UpdateError> {
        let env = &self.inner.env;
        if env.installation_kind == InstallationKind::Msi {
            return Err(UpdateError::UnsupportedInstallation);
        }
        let mut shared = self.shared();
        if shared.state.is_busy() {
            return Err(UpdateError::Busy);
        }
        let Some(metadata) = shared.state.metadata.clone() else {
            return Err(UpdateError::InvalidMetadata);
        };
        if metadata.version != version {
            return Err(UpdateError::InvalidMetadata);
        }
        if matches!(
            shared.state.state,
            UpdatePhase::Ready | UpdatePhase::Blocked
        ) {
            return Ok(shared.state.clone());
        }
        let lock = lock_downloads(&env.root)?;
        self.inner.cancel.store(false, Ordering::SeqCst);
        shared.artifact = None;
        shared.state = UpdateState {
            metadata: Some(metadata),
            ..self.phase(UpdatePhase::Downloading)
        };
        let state = shared.state.clone();
        drop(shared);
        let service = self.clone();
        std::thread::spawn(move || {
            service.finish_download(&version);
            drop(lock);
        });
        Ok(state)
    }

    fn finish_download(&self, version: &str) {
        let result = self.fetch(version);
        let mut shared = self.shared();
        let shown = shared.state.metadata.clone();
        shared.state = match result {
            // Asked to stop at the last moment: the finished file stays for the next click.
            _ if self.inner.cancel.load(Ordering::SeqCst) => UpdateState {
                metadata: shown,
                ..self.phase(UpdatePhase::Available)
            },
            Ok((metadata, artifact)) => {
                shared.artifact = Some(artifact);
                UpdateState {
                    received_bytes: metadata.size_bytes,
                    metadata: Some(metadata),
                    install_token: Some(uuid::Uuid::new_v4().to_string()),
                    ..self.phase(UpdatePhase::Ready)
                }
            }
            Err(error) => UpdateState {
                metadata: shown,
                error_code: Some(error),
                ..self.phase(UpdatePhase::Error)
            },
        };
    }

    fn fetch(&self, version: &str) -> Result<(ReleaseMetadata, Artifact), UpdateError> {
        let env = &self.inner.env;
        let (network, now, exact) = ((env.network)(), (env.now)(), version.to_owned());
        let metadata = self.cancellable(METADATA_TIMEOUT, move || async move {
            network.exact(&exact, now).await
        })?;
        if !is_newer(&metadata.version, &env.current_version) {
            return Err(UpdateError::NotNewer);
        }
        let folder = prepare_cache(&env.root, &metadata).map_err(|err| {
            log::warn!("cannot prepare the update folder: {err}");
            UpdateError::DownloadFailed
        })?;
        let path = folder.join(metadata.file_name());
        // An earlier download counts only after its bytes are hashed again.
        if let Ok(Some(artifact)) = Artifact::open(&path, &metadata) {
            return Ok((metadata, artifact));
        }
        let part = path.with_extension("exe.part");
        std::fs::remove_file(&part).ok();
        let mut output = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(storage_error)?;
        let (network, wanted, progress) = ((env.network)(), metadata.clone(), self.clone());
        let result = self
            .cancellable(DOWNLOAD_TIMEOUT, move || async move {
                network
                    .download(&wanted, &mut output, |received| {
                        progress.shared().state.received_bytes = received;
                    })
                    .await
            })
            .and_then(|()| std::fs::rename(&part, &path).map_err(storage_error));
        if let Err(error) = result {
            std::fs::remove_file(&part).ok();
            return Err(error);
        }
        match Artifact::open(&path, &metadata)? {
            Some(artifact) => Ok((metadata, artifact)),
            None => Err(UpdateError::DownloadFailed),
        }
    }

    /// Network work that ends at once when the user cancels.
    fn cancellable<T, F>(
        &self,
        limit: Duration,
        work: impl FnOnce() -> F + Send + 'static,
    ) -> Result<T, UpdateError>
    where
        T: Send + 'static,
        F: std::future::Future<Output = Result<T, UpdateError>>,
    {
        let service = self.clone();
        run_async(move || async move {
            let cancelled = service.inner.cancelled.notified();
            if service.inner.cancel.load(Ordering::SeqCst) {
                return Err(UpdateError::DownloadFailed);
            }
            tokio::select! {
                _ = cancelled => Err(UpdateError::DownloadFailed),
                result = tokio::time::timeout(limit, work()) => {
                    result.unwrap_or(Err(UpdateError::DownloadFailed))
                }
            }
        })
    }

    /// Stops a download; there is nothing to stop in any other state. An installation cannot be
    /// cancelled.
    pub fn cancel(&self) -> Result<(), UpdateError> {
        match self.shared().state.state {
            UpdatePhase::Downloading => {
                self.inner.cancel.store(true, Ordering::SeqCst);
                self.inner.cancelled.notify_waiters();
                Ok(())
            }
            UpdatePhase::Applying | UpdatePhase::Checking => Err(UpdateError::Busy),
            _ => Ok(()),
        }
    }

    /// Installs the ready file. Refused while a session is active; the user has to click again
    /// after it ended.
    pub fn apply(&self, token: String) -> Result<(), UpdateError> {
        let env = &self.inner.env;
        if env.installation_kind == InstallationKind::Msi {
            return Err(UpdateError::UnsupportedInstallation);
        }
        let (ready, mut artifact) = {
            let mut shared = self.shared();
            if shared.state.is_busy() {
                return Err(UpdateError::Busy);
            }
            let is_ready = matches!(
                shared.state.state,
                UpdatePhase::Ready | UpdatePhase::Blocked
            );
            if !is_ready || shared.state.install_token.as_deref() != Some(token.as_str()) {
                return Err(UpdateError::InvalidToken);
            }
            let Some(artifact) = shared.artifact.take() else {
                return Err(UpdateError::InvalidToken);
            };
            let ready = UpdateState {
                state: UpdatePhase::Ready,
                error_code: None,
                ..shared.state.clone()
            };
            shared.state = UpdateState {
                state: UpdatePhase::Applying,
                install_token: None,
                ..ready.clone()
            };
            (ready, artifact)
        };
        let Some(metadata) = ready.metadata.clone() else {
            return Err(self.settle(ready, None, UpdateError::InvalidToken));
        };
        if !artifact.is_sound(&metadata) {
            return Err(self.settle(ready, None, UpdateError::HashMismatch));
        }
        if let Err(error) = env.installer.preflight() {
            let blocked = UpdateState {
                state: UpdatePhase::Blocked,
                ..ready
            };
            return Err(self.settle(blocked, Some(artifact), error));
        }
        let service = self.clone();
        std::thread::spawn(move || {
            if let Err(error) = service.inner.env.installer.run(&metadata.version) {
                let artifact = artifact.is_sound(&metadata).then_some(artifact);
                service.settle(ready, artifact, error);
            }
        });
        Ok(())
    }

    /// Ends an attempt: back to `state` with the reason, or to an error when the file is gone.
    fn settle(
        &self,
        state: UpdateState,
        artifact: Option<Artifact>,
        error: UpdateError,
    ) -> UpdateError {
        let mut shared = self.shared();
        shared.state = if artifact.is_some() {
            UpdateState {
                error_code: Some(error),
                ..state
            }
        } else {
            UpdateState {
                metadata: state.metadata,
                error_code: Some(error),
                ..self.phase(UpdatePhase::Error)
            }
        };
        shared.artifact = artifact;
        let state = shared.state.clone();
        drop(shared);
        self.watch_blocked(&state);
        error
    }

    /// While blocked, looks again now and then. When the sessions are over the state becomes
    /// ready; nothing is installed without a new click.
    fn watch_blocked(&self, state: &UpdateState) {
        if state.state != UpdatePhase::Blocked
            || std::mem::replace(&mut self.shared().watched, true)
        {
            return;
        }
        let service = self.clone();
        // It gives up `watched` under the lock under which it saw that the state has changed, so
        // no blocked state is ever left without a watcher.
        std::thread::spawn(move || loop {
            std::thread::sleep(BLOCKED_POLL);
            {
                let mut shared = service.shared();
                if shared.state.state != UpdatePhase::Blocked {
                    shared.watched = false;
                    return;
                }
            }
            let result = service.inner.env.installer.preflight();
            let mut shared = service.shared();
            if shared.state.state == UpdatePhase::Blocked {
                shared.state.error_code = result.err();
                if result.is_ok() {
                    shared.state.state = UpdatePhase::Ready;
                }
            }
            if shared.state.state != UpdatePhase::Blocked {
                shared.watched = false;
                return;
            }
        });
    }
}

/// A clock that went back allows one check, which then stores the new time.
fn is_check_due(now_ms: i64, last_ms: Option<i64>) -> bool {
    match last_ms.and_then(|last| now_ms.checked_sub(last)) {
        Some(passed) => !(0..CHECK_INTERVAL_MS).contains(&passed),
        None => true,
    }
}

// ---------------------------------------------------------------- the one of this process

static SERVICE: OnceLock<Option<UpdateService>> = OnceLock::new();
static PREVIOUS_RESULT: OnceLock<UpdateError> = OnceLock::new();

/// Told by the worker on the command line when it had to start the old version again.
pub fn set_previous_result(error: UpdateError) {
    PREVIOUS_RESULT.set(error).ok();
}

/// `UnsupportedInstallation` for a program that is not the installed one.
pub fn service() -> Result<&'static UpdateService, UpdateError> {
    SERVICE
        .get_or_init(|| {
            if !crate::platform::is_installed() || !crate::platform::is_running_from_installed_exe()
            {
                return None;
            }
            let service = UpdateService::new(production_environment());
            if let Some(error) = PREVIOUS_RESULT.get() {
                service.report_previous(*error);
            }
            Some(service)
        })
        .as_ref()
        .ok_or(UpdateError::UnsupportedInstallation)
}

pub fn state_json() -> String {
    match service() {
        Ok(service) => service.state(),
        Err(error) => UpdateState {
            error_code: Some(error),
            ..UpdateState::new(UpdatePhase::Idle, InstallationKind::Installed)
        },
    }
    .to_json()
}

fn production_environment() -> Environment {
    use hbb_common::config::{Config, LocalConfig};
    let kind = if crate::platform::windows::is_msi_installed().unwrap_or(false) {
        InstallationKind::Msi
    } else {
        InstallationKind::Installed
    };
    Environment {
        root: Config::path(CACHE),
        current_version: crate::VERSION.to_owned(),
        installation_kind: kind,
        network: Box::new(|| Network::system(Config::get_socks())),
        now: Box::new(Utc::now),
        last_check: Box::new(|| LocalConfig::get_option(LAST_CHECK_KEY).parse().ok()),
        set_last_check: Box::new(|at| {
            LocalConfig::set_option(LAST_CHECK_KEY.to_owned(), at.to_string())
        }),
        known_release: Box::new(|| LocalConfig::get_option(KNOWN_RELEASE_KEY)),
        // An empty value removes the option.
        set_known_release: Box::new(|release| {
            LocalConfig::set_option(KNOWN_RELEASE_KEY.to_owned(), release)
        }),
        installer: Box::new(super::update_install::ElevatedInstaller {
            scope: super::update_gate::UpdateScope::current(),
            server: super::update_install::ServerQuery::SYSTEM,
        }),
    }
}
