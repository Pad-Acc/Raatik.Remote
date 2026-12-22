# RaatikDesk Updates Using AutoFi Infrastructure Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Publish through AutoFi's uploader/API/Drive chain and let users explicitly update RaatikDesk without disrupting support sessions.

**Architecture:** Add an isolated RaatikDesk catalog to WebV3 and an explicit product branch to AutoFi UpdateUploader. Rust owns trusted metadata/download/install state; Flutter presents user actions; the existing Windows installer gains connection and file guards.

**Tech Stack:** Existing WebV3 ASP.NET Core/EF Core/PostgreSQL/Wolverine; net6 uploader/Drive chunk API; Rust 1.75/sha2/Windows IPC; FRB 1.80.1; Flutter 3.22.3 local/3.24.5 release.

**Spec:** [Design §7](../specs/2026-11-08-raatikdesk-core-ui-history-update-design.md), [AutoFi source investigation](../specs/2026-11-08-autofi-update-reference.md). The owner's latest decision supersedes the preliminary separate signed-manifest-host proposal.

**Binding details:** [UP-C01–UP-C08](../specs/2026-11-08-raatikdesk-update-contract.md) fixes API/schema/response types, idempotent sidecar/receipt, states/errors, gate primitive and the twelve-step installer transaction. [Update fixtures](2026-11-08-raatikdesk-examples/update-fixtures.json) are mandatory test inputs. In particular, use the trusted installed executable as elevated worker; do not launch the downloaded user-writable packer directly with UAC or reuse legacy taskkill scripts.

## Revision 2026-12-22: upstream 1.5.5 and installed-only

This plan and the contract were aligned with the branch `raatik/2026.12-upstream-1.5.5`. Where an older 2026-11-08 document (delivery, executor contract, design, `code-examples.md`, `acceptance-cases.json`) still mentions a portable mode or `UpdaterVersions.Manage`, this plan and the update contract win. There is no portable update path; the «portable launch» row of `acceptance-cases.json` is obsolete.

### Facts of the branch the implementers must rely on

- **Upstream's updater is not reused.** `src/updater.rs::check_update` returns early for custom clients and, upstream, accepts only metadata signed with upstream's key from `github.com/rustdesk` (`src/updater/artifact.rs`); `main_set_common("update-me")` accepts only an artifact verified that way. Do not call `update_to_verified`, `VERIFIED_UPDATE_ARTIFACT` or `update_me`. Keep both custom-client gates closed (`src/updater.rs::check_update`, `src/common.rs::check_software_update`).
- **Symbols at 1.5.5:** `get_update_download_file_from_url` (`src/updater/artifact.rs`), `update_to_verified(file, sha256, size)` (`src/platform/windows/verified_update.rs`), `update_me_msi(msi, expected_sha256, quiet)` (`src/platform/windows.rs`). `src/ipc.rs` still exists and holds `Data`; authorization and pipe code are in `src/ipc/{auth,windows}.rs`. Option keys are in `libs/base/src/config/keys.rs` (`use base::config::keys`); no new key is needed.
- **Main IPC** (`src/ipc/auth.rs::authorize_windows_main_ipc_connection`) accepts a peer that is SYSTEM, or in the server's session, or an elevated administrator, **and** whose exe path equals the server's exe. The client also checks the server (`src/ipc/windows.rs::ensure_server`). So nothing that runs from a download or staging folder can query the service; only the installed exe can. Nothing in this feature may depend on anything else.
- **The service after an install.** Upstream's update restarts the service only if it was RUNNING at that moment (`src/platform/windows.rs::update_me`, `is_self_service_running` → `restore_service_cmd`); a stopped or START_PENDING service stays down. The fork's install transaction **must end with the service running**, unless the user removed it on purpose (`stop-service=Y`). A saved `stop-service=Y` survives an install (`windows.rs::get_create_service`), so then no service is created.
- **Launch rules.** A plain launch of an exe that is not the installed one goes to the install page; launches with arguments are exempt (`src/raatik/launch_mode.rs::must_show_install_page`). If a RaatikDesk window is already open, `flutter/windows/runner/main.cpp` only brings it forward, or hands the arguments to it unless one is in the whitelist. A command that `core_main` finishes itself (returns `None`) exits before that check.
- **Home gate.** With the Windows service running but its server not answering for 60 s the home page shows failed/Retry; with the service stopped it shows «سرویس اجرا نشده» after about 10 s (`flutter/lib/raatik/home/service_gate.dart`). A service restart during an update must finish well within that, and the service must be running before the UI is relaunched.
- **Auto-retry** (`src/raatik/retry.rs`) is about sessions only. It does not apply to update downloads.
- **Checks available:** `raatik-check` analyzes Dart (`raatik/dev/analyze-dart.sh`), and a local Rust compile/test loop exists (`raatik/dev/README.md`).

### What each task produces and the next one consumes

| Task | Produces | Consumed by |
|---|---|---|
| UP-1 (W) | `RaatikDeskVersionDto` wire format; POST `/api/raatikdesk-versions`; GET `latest` and `versions/{version}` | UP-2 registration; UP-3 check and install revalidation |
| UP-2 (A, R) | uploader branch, sidecar/receipt; `raatik-payload.json` inside the packed installer; `verify_release_version.py`; installer + sidecar CI artifact | UP-3 (worker checks the payload inventory); release |
| UP-3 (R) | `UpdateState` JSON, `UpdateService`, error codes, connection/install leases, elevated worker, extract-only packer, gate file created by the installer, relaunch handshake | UP-4 FFI and UI |
| UP-4 (R) | FFI `raatik_update_*`, UI, owner check-list rows | release |

### Open questions (use the recommended answer unless the coordinator says otherwise; list each in the final report)

- **Q1. How are the tray and main UI processes closed before files are replaced?** They listen on no IPC channel. Recommended: only after the exclusive lease is held and the server reports `active_count` 0 (so no session exists): stop the service through SCM, post `WM_CLOSE` to the verified install-dir processes, wait 15 s, then terminate only those still alive, identified by PID + creation time. This relaxes «بدون forced kill» for processes proved to hold no session.
- **Q2. The gate file is missing when a session is admitted** (hand-copied or damaged install). Recommended: admit the session and log a warning; only installation refuses (`state_unknown`). A missing file must never stop remote support.
- **Q3. Has a 2027.0.1 build without the updater reached a customer** (the Task 10 test build has the same number)? Recommended: distribute no 2027.0.1 before UP-4 is in it; if one is already out, the first update-enabled build is 2027.0.2.
- **Q4. «The worker can talk to the service» cannot be proved against a real SYSTEM service on this workstation.** Recommended: an in-process Windows test (test exe as server and as client through the real `authorize_windows_main_ipc_connection`), plus the owner check-list row U1 for the real service (an update only installs after the server answers). Stop and report only if that test fails.

## Global Constraints

- Windows x86_64; schema1; appId `RaatikDesk`; canonical numeric three-part version.
- API `https://api.raatik.com`; initial artifact `https://drive.raatik.com/download-private/`; preserve download token, redact query from logs.
- Existing AutoFiVersion/UpdaterVersion DTOs, license rules, catalogs and default ZIP upload behavior stay unchanged.
- Normal TLS validation, SHA-256, declared-size checks; no Flutter executable path/URL, TLS bypass, embedded credentials or new signing infrastructure.
- Public check/download requires no accounting license or login; publishing requires the existing `Permissions.Versions.Manage` permission.
- Startup metadata check after30s, at most once per24h; explicit About check bypasses throttle. Metadata max64KiB; at most3 HTTPS redirects.
- No install while incoming/outgoing sessions exist; no countdown, unattended install or forced disconnect. Preserve ID/server settings/history/branding and `asInvoker`.
- Exact copy «نسخهٔ جدید موجود است» and «به‌روزرسانی». Installed Windows only; no portable path. Use existing theme/RTL and 44px targets.
- Keep Rust1.75, bridge1.80.1/cargo-expand1.0.95 pins; no hbb_common edits or generated bridge commits.
- First update-enabled version `2027.0.1` (already set in all version files; see Q3).
- The executor runs no native update case (update during a session, declined elevation, truncated or tampered download, data kept after update) on a real or virtual machine; automated tests apply, native cases are owner check-list rows marked `not-run`. No UAC prompt on this workstation.
- Use `rtk` commands. No actual release dispatch, version bump, secret retrieval, migration/deployment or publication during planning.

## Review Focus

1. A RaatikDesk release never changes versions offered to AutoFi customers — UP-1/UP-2.
2. Permanent Drive URLs redirect to object storage without lost tokens or leaked credentials — UP-3.
3. Another process connects between download and apply; installation must not kill it — UP-3/UP-4.
4. Replaced/truncated installer and UAC denial leave the current app usable — UP-3/UP-4.
5. Filename/workflow version cannot disguise an older executable — UP-2.

## Repository and wire contract

**W:** `D:/Projects/RAATIK/1_Main/AutoFi.Web.V3/AutoFiWebV3`; **A:** `D:/Projects/RAATIK/1_Main/AutoFi`; **R:** `D:/Projects/RAATIK/RaatikRemote/rustdesk`. Paths in tasks are relative to these roots. RaatikDrive's current API needs no source change; provision site `raatikdesk-updates` during authorized deployment.

Exact metadata/registration camelCase fields: `schema:1`, `appId:"RaatikDesk"`, `platform:"windows-x86_64"`, `version:"X.Y.Z"`, UTC ISO8601 `releaseDate`, `downloadUrl`, positive int64 `sizeBytes`, lowercase 64-hex `sha256`. The permanent URL includes its download capability; it is not a publishing credential. Never use actual token values in tests/docs/logs.

GET `/api/Updates/raatikdesk/latest`: 200 metadata or404 if empty. GET `/api/Updates/raatikdesk/versions/{version}`: immutable metadata for install revalidation, or404. POST `/api/raatikdesk-versions`: same DTO, 201 created/200 identical retry/409 differing content at same version; 400 invalid, 401/403 unauthorized. Greatest numeric major/minor/patch wins, not publication date. No dashboard or mutable/delete endpoint in V1; corrections publish a greater version.

### Task UP-1: Isolated API catalog

**Files (W):**
- Create under `src/AutoFiWebV3.Api/Features/RaatikDeskVersion/`: `RaatikDeskVersionModule.cs`, `Entities/RaatikDeskVersion.cs`, `EfConfigs/RaatikDeskVersionConfig.cs`, `Models/RaatikDeskVersionDto.cs`, `Commands/PublishRaatikDeskVersionCommand.cs`, `Queries/GetRaatikDeskVersionQuery.cs`.
- Generate `src/AutoFiWebV3.Api/DatabaseConfigs/Migrations/<timestamp>_AddRaatikDeskVersions.cs`, designer and snapshot with EF tooling.
- Test (all in `tests/AutoFiWebV3.Api.Tests/RaatikDeskVersion/`, including the 401/403 cases): `RaatikDeskVersionTests.cs`, `RaatikDeskApiHost.cs` modelled on `FormTutorials/FormTutorialApiHost.cs` (test authentication, real permission policy, `SupportAssistantPostgresFixture`, which needs Docker), `Fixtures/raatikdesk-update.json` (exact copy of `update-fixtures.json`; add the `Content Include` line to the test csproj).
- The test host runs Wolverine with `TypeLoadMode.Static`: after adding the handlers run `dotnet run --project ./src/AutoFiWebV3.Api -- codegen write` and commit the generated handlers as the repo does.
- Work on branch `feat/raatikdesk-update-catalog` from clean `main`.

**Interfaces:** `RaatikDeskVersionDto(int Schema,string AppId,string Platform,string Version,DateTimeOffset ReleaseDate,string DownloadUrl,long SizeBytes,string Sha256)`; `PublishRaatikDeskVersionCommand.Command(Guid RequestUserId,RaatikDeskVersionDto Input)` -> handler `Task<PublishResult> HandleAsync(Command,CancellationToken)`, result Guid Id/bool Created; `GetRaatikDeskVersionQuery.Query(string? Version)` -> `Task<RaatikDeskVersionDto?> HandleAsync(Query,CancellationToken)`, null means latest. Entity follows AggregateRoot<Guid>, unique `(Platform,Version)`, numeric Major/Minor/Patch columns. Fixed schema/app/platform; nonnegative int32 version components; validate host/path/size/hash. Server stores metadata, never fetches a publisher-selected URL.

- [x] **Step 1: Write API/DB tests.** Seed separate AutoFi/updater rows and RaatikDesk2026.9.30/2026.10.1 with reversed release dates. Assertions: `Assert.Equal("2026.10.1", latest.Version)`, old AutoFi result unchanged, anonymous GET200, anonymous POST401, nonpublisher403, identical retry200, altered hash409, concurrent duplicate one row, wrong host/HTTP/version400, empty404. Use existing PostgreSQL fixture for uniqueness, not InMemory-only proof.
- [x] **Step 2: Run red.** W: `rtk dotnet test tests/AutoFiWebV3.Api.Tests/AutoFiWebV3.Api.Tests.csproj --filter FullyQualifiedName~RaatikDeskVersion`. Expect missing route/type/assertion failure, not environment failure.
- [x] **Step 3: Implement slice and additive migration.** Follow UpdaterVersionModule/commands and assembly EF/module discovery. Reuse `Permissions.Versions.Manage` (as `UpdaterVersionModule` does since the 2026-11-24 permission catalog migration); map validation/conflict statuses including unique-index race. Generate via `rtk dotnet ef migrations add AddRaatikDeskVersions --project src/AutoFiWebV3.Api --startup-project src/AutoFiWebV3.Api --output-dir DatabaseConfigs/Migrations`; use existing design-time configuration, no production apply.
- [x] **Step 4: Run green.** The filtered tests; apply migration to disposable database, inspect SQL for only additive table/index, run old update endpoint regressions. No production connection strings in commands.
- [x] **Step 5: Commit W only.** Stage feature/tests/migration/snapshot; `rtk git commit -m "feat: add isolated RaatikDesk release catalog"`.

### Task UP-2: Extend existing uploader and gate release provenance

**Files:** A modify `AutoFi.Acc.UpdateUploader/Program.cs` and its csproj; create `AutoFi.Acc.UpdateUploader/RaatikDeskPackage.cs`; create `Tests/AutoFi.Acc.UpdateUploader.Tests/AutoFi.Acc.UpdateUploader.Tests.csproj` and `RaatikDeskPublishTests.cs` (the uploader has no tests today) (net6 and existing xUnit/test SDK versions, project reference, InternalsVisibleTo). R create `raatik/verify_release_version.py`, `raatik/test_verify_release_version.py`, `raatik/README-UPDATES.md`; modify `.github/workflows/raatik-windows.yml`, `build.py` and `libs/portable/build.rs` only for consistent artifact metadata/gating. `Cargo.toml`, `libs/portable/Cargo.toml`, `flutter/pubspec.yaml` and the workflows already say `2027.0.1`; UP-2 verifies them and changes no version. The workflow also writes the sidecar (UP-C02) and uploads it with the installer.

**The existing guard.** `Program.Main` calls `VerifyPackageSource(filePath)` before anything else: it reads `X.Y.Z` from the text after the first `-` in the file name, opens the file as a ZIP and requires every `AutoFi.*` dll/exe inside to carry that version and one `version+commit` stamp (the `origin/master` check itself is in `upload-update.bat`). An installer exe would reach `ZipFile.OpenRead` and crash, so the `--product raatikdesk` branch is taken **before** that guard. The guard stays unchanged for every call without `--product`; test both directions (an AutoFi ZIP without a valid stamp is still refused; a RaatikDesk call never goes through the ZIP path and an AutoFi ZIP passed with `--product raatikdesk` is refused). Today a failed upload exits 0; only the new branch gets the exit codes of UP-C02.

**Never run the real uploader to test: it uploads for real.** Its csproj copies `.env` (real credentials) to the output, including the output of a referencing test project: tests must not call `Config.Load`, must inject a fake configuration and HTTP handler, and must remove any `.env` copied to the test output. Work on branch `feat/raatikdesk-publisher` from clean `master`.

**Interfaces:** Keep `<zip-path>` default CLI. New syntax `<exe-path> --product raatikdesk --metadata <sidecar-path>`; exact sidecar/receipt/exit rules in UP-C02. Require `RaatikDesk-<version>-install.exe`. `RaatikDeskPackage.Validate(string path)->RaatikDeskPackage` returns Path/Version/Length/Sha256 after PE validation. Config defaults and environment names are fixed in UP-C02. `verify_release_version.py --version X.Y.Z --exe <packed-path> --runner <native-runner-path>` checks all source versions and both PE/runtime versions. Also create `raatik/generate_payload_manifest.py` and `raatik/test_payload_manifest.py`; generate the exact payload manifest defined in UP-C02 before packing. No mutable upload-time timestamp.

- [x] **Step 1: Write fake-HTTP/PE and Python tests.** Assert default AutoFi ZIP routing unchanged; RaatikDesk routes exclusively to new site/catalog; wrong brand/x64/version rejected before upload. `Assert.Equal(0, registrationCalls)` on local-vs-Drive hash/size mismatch; final upload failure exits nonzero; registration retry is idempotent. Inject delay to test429 retry without real65s waits. Assert logs contain no auth body/token/query; Python mismatch of each source/resource fails, matching normalized version passes.
- [x] **Step 2: Run red.** A `rtk dotnet test Tests/AutoFi.Acc.UpdateUploader.Tests/AutoFi.Acc.UpdateUploader.Tests.csproj`; R `rtk proxy python raatik/test_verify_release_version.py`. Expected absent product branch/validator/gate.
- [x] **Step 3: Implement product branch, reuse chunk/retry/login flow.** Do not copy the upload engine. Pass product through completion/registration, compare final Drive size/checksum against local values before POST, retain permanent URL rather than expiring S3 redirect. RaatikDesk uses certificate-validating HTTP clients, not CreateInsecureHttpClient. Redact response URLs/secrets in new branch. Keep original ZIP validator/routing unchanged. Add only small HTTP/delay test seams.
- [x] **Step 4: Wire gate and run green.** After final install EXE packaging and before workflow artifact upload, run verifier plus existing icon/UAC gates. Run new tests. README gives explicit uploader command and deployment order; CI building does not auto-publish. Never modify artifact after its verified hash. Actual version selection/CI dispatch remain release actions.
- [x] **Step 5: Commit each repository separately.** A `feat: publish RaatikDesk through existing release uploader`; R `build: verify RaatikDesk release version consistency`. No secrets, EXE or automatic version bump.

### Task UP-3: Trusted download and cross-process installation guard

**Files (R):** create `src/raatik/updates.rs`, `src/raatik/update_gate.rs`, `src/raatik/update_install.rs`, `src/raatik/update_tests.rs`; reuse `src/raatik/mod.rs` from HI-1. Modify `src/ipc.rs` (`Data::RaatikUpdateStatus`), `src/server/connection.rs`, `src/client/io_loop.rs`, `src/port_forward.rs`, `src/platform/windows.rs`, `src/core_main.rs`, `libs/portable/src/main.rs`. Gate acquisition is owned by transport lifetime per UP-C05, not a temporary lock inside Client::start. Add packer tests in its Rust module.

**Interfaces:** `ReleaseMetadata` matches UP-1; exact `UpdateState` and all nine states including `applying`/installationKind are defined in UP-C03. `UpdateService::check(force:bool)->Result<UpdateState,UpdateError>`, `download(version:String)->Result<UpdateState,UpdateError>`, `cancel()->Result<(),UpdateError>`, `state()->UpdateState`, `apply(token:String)->Result<(),UpdateError>`. download returns after starting the job. Service owns path/metadata/token; never accepts Flutter path/URL. Error variants and limits are fixed in UP-C04.

The `UpdateService` lives in the interactive main UI process (the FFI runs there), not in the Windows service. Upstream's updater is not reused (see the facts above); `src/updater.rs` stays unchanged.

`try_acquire_install_lease(scope:&UpdateScope)->Result<InstallLease,UpdateError>` and `acquire_connection_lease(scope:&UpdateScope)->Result<ConnectionLease,UpdateError>` use the exact file/ACL/LockFileEx protocol in UP-C05. The elevated worker owns the exclusive lock; no lock inheritance or service-held lock through service shutdown. `UpdateScope` is the installed directory only; a process that is not installed, and any non-Windows build, takes no lease. IPC reports protocol/status only and is answered by the server process (the only main IPC listener). An unreachable or old server fails closed for installation; all session admission holds shared lifetime leases (missing gate file: Q2).

- [x] **Step 1: Write Rust parser/downloader/lease tests.** Numeric newer comparison, wrong schema/app/platform/hash/size and >65536-byte metadata rejected. Fake HTTPS fixture: valid Drive→object-store redirect works, fourth redirect/HTTP/private/loopback/link-local fails, no auth headers forwarded, download query preserved; truncated/oversized/hash mismatch/cancel never yields token. Real second-process helper: connection wins before apply => `ActiveConnections` and zero installer calls; install lease wins => connection receives retryable updating state; owner crash unlocks. Replacing verified file before launch must be denied. IPC test of Q4: a client running the same exe is accepted by the main-IPC authorization and gets a `RaatikUpdateStatus` reply. Inject clock/network/launcher, no real production requests.
- [x] **Step 2: Run red.** *(2026-12-22: not done in this order; the first tests were written after the code. Seven rules were broken on purpose instead, and the review fixes had failing tests first.)* R `rtk cargo test --features flutter --lib raatik::update_tests`; expected missing contract/behavior. Missing LLVM/vcpkg/bridge is recorded separately.
- [x] **Step 3: Implement bounded state/download.** Reuse existing HTTP/runtime/sha2 utilities; enforce spec URL/redirect rules and normal TLS, .part then atomic verified rename. Protect update directory to current user/admins. Never trust cache by length alone. Persist last successful check time in existing config style; errors leave app usable. Upstream's `download-new-version`/`update-me` stay unusable for the custom client: add the guard of UP-C06 and a test; preserve upstream non-custom behavior.
- [x] **Step 4: Implement and verify each UP-C06 substep in order.** Trusted current EXE elevation → protected copy/API hash verification → extract-only packer → payload inventory → worker-held gate/protocol check → backup/journal → graceful process/service stop → per-file replace (rename-aside) → service running again → rollback or READY/relaunch. Use explicit signatures/CLI/pipe contracts in UP-C05/C06; no legacy taskkill/update_to shortcut. The installer (`install_me`, silent install) creates the gate file of UP-C05. Add fault tests for the service rule (stopped before the update → running after; `stop-service=Y` → not created; rollback and abort leave it running). Add every fault test listed in UP-C08, then run root Rust tests and `rtk cargo test --manifest-path libs/portable/Cargo.toml`. Each substep must have its check before the next one. Native UAC/recovery evidence remains IN-1.
- [x] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: verify RaatikDesk downloads and guard installation"`; review no arbitrary execution or forced session-kill bypass in custom flow.

### Task UP-4: Explicit update UI

**Files (R):** create `flutter/lib/raatik/update/update_controller.dart`, `update_panel.dart`, `flutter/test/raatik_update_test.dart`; modify `src/flutter_ffi.rs`, `src/common.rs` custom-client check branch, `flutter/lib/desktop/pages/desktop_home_page.dart`, `flutter/lib/desktop/pages/desktop_setting_page.dart`, `flutter/lib/desktop/widgets/update_progress.dart`, `src/lang/fa.rs`; use English fallback keys from UP-C04/C08, no speculative translation edits. Reuse UP-3 backend.

**Interfaces:** FFI `raatik_update_check(force:bool)->Result<String,String>`, `raatik_update_download(version:String)->Result<String,String>`, `raatik_update_state()->String`, `raatik_update_cancel()->Result<(),String>`, `raatik_update_apply(token:String)->Result<(),String>`; state JSON/error codes from UP-3. Dart `RaatikUpdateController` exposes `ValueListenable<UpdateSnapshot> state`, `Future<void> check({bool force=false})`, `download()`, `cancel()`, `apply()`, and synchronous `void dispose()`. Backend owns token; widgets see state/actions, not file paths. Generate bridge with existing pinned workflow command.

- [x] **Step 1: Write widget tests.** `available_shows_owner_copy`, `startup_metadata_only`, `download_never_auto_applies`, `session_blocks_apply`, `idle_requires_new_click`, `cancel_preserves_app`, `offline_retry`. Assert exact Persian labels; ready+60s => `expect(applyCalls,0)`; active blocks install with reason; becoming idle still0 until click; About bypasses24h. MSI gives unsupported-installation explanation. Keyboard action and480x680/RTL no overflow.
- [x] **Step 2: Run red.** Flutter `rtk proxy fvm flutter test test/raatik_update_test.dart`; root Rust filter from UP-3. Expect missing state/controller behavior.
- [x] **Step 3: Integrate Home/About and explicit actions.** At30s check metadata only; network failure does not show a blocking startup dialog. About exposes current version/check/error/retry. Banner only for newer validated metadata. Download click gives progress/cancel; ready requires another explicit apply action; remove custom flow's existing submitTimeout5 auto-install. If active, keep ready awaiting another click after idle. Poll download state only while observed, dispose timers; do not route through upstream website.
- [x] **Step 4: Run green.** Flutter widget test, Rust filters and packer tests; `raatik-check` (Rust + Dart analysis) on the pushed branch when a push is authorized. MSI stays «unsupported installation». The downloaded installer is only ever started with arguments, so the installed-only rule does not redirect it. Then append these rows, all `not-run`, to the check list in `docs/superpowers/evidence/2026-12-22-upstream-1.5.5/acceptance.md` (if Task 10 has not written it yet, hand them to Task 10):

| Id | Action | What should be seen |
|---|---|---|
| U1 | با نسخهٔ قدیمی‌تر، «به‌روزرسانی» را بزنید و تا آخر نصب کنید | برنامه با نسخهٔ جدید باز می‌شود و «سرویس اجرا نشده» نمی‌ماند |
| U2 | وقتی یک اتصال فعال است، نصب را بزنید | نصب انجام نمی‌شود و اتصال قطع نمی‌شود |
| U3 | در پنجرهٔ اجازهٔ ویندوز «No» بزنید | نسخهٔ فعلی کار می‌کند |
| U4 | هنگام دریافت، شبکه را قطع کنید | پیام خطا و امکان دریافت دوباره |
| U5 | فایل دریافت‌شده را پیش از نصب دست‌کاری کنید | نصب نمی‌شود و دریافت دوباره خواسته می‌شود |
| U6 | پس از به‌روزرسانی، شناسه، تنظیمات سرور و تاریخچه را ببینید | همان قبلی‌ها هستند |

- [x] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: add explicit RaatikDesk update notification and action"`.

## Deployment order and handoff

1. After explicit release authorization, deploy additive W migration/endpoints, authorize existing publishing account, provision Drive site `raatikdesk-updates` through current administration.
2. Choose real release number; build and pass version/branding/icon/UAC gates; publish final verified EXE through extended uploader with existing secure credentials. Metadata registration follows complete upload/hash checks.
3. Verify public metadata, permanent-link→object-store chain, TLS/hash and unchanged old AutoFi license/self-updater endpoints from clean clients. Evidence redacts capability query.
4. Manually deliver the first update-enabled build: existing custom clients currently return early from update checks, and the manual install creates the gate file. The owner tests a subsequent higher version (rows U1–U6) before wider distribution.

No new host or signing-key decision is pending. API deployment, vault provisioning, account permission, selected version and native acceptance are release prerequisites, not completed work.

## Self-review

UP-1 isolates catalog/types; UP-2 verifies publication; UP-3 verifies download and connection/file races; UP-4 enforces consent. All Review Focus items have automated tests; native behavior is on the owner's check list, not run by the executor. No accounting-license dependency, new dashboard or generic product framework. Hash/TLS trusts the authorized API/publisher; compromise of that service is outside this V1 guarantee.
