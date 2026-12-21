# RaatikDesk Updates Using AutoFi Infrastructure Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Publish through AutoFi's uploader/API/Drive chain and let users explicitly update RaatikDesk without disrupting support sessions.

**Architecture:** Add an isolated RaatikDesk catalog to WebV3 and an explicit product branch to AutoFi UpdateUploader. Rust owns trusted metadata/download/install state; Flutter presents user actions; the existing Windows installer gains connection and file guards.

**Tech Stack:** Existing WebV3 ASP.NET Core/EF Core/PostgreSQL/Wolverine; net6 uploader/Drive chunk API; Rust 1.75/sha2/Windows IPC; FRB 1.80.1; Flutter 3.22.3 local/3.24.5 release.

**Spec:** [Design §7](../specs/2026-11-08-raatikdesk-core-ui-history-update-design.md), [AutoFi source investigation](../specs/2026-11-08-autofi-update-reference.md). The owner's latest decision supersedes the preliminary separate signed-manifest-host proposal.

**Binding details:** [UP-C01–UP-C08](../specs/2026-11-08-raatikdesk-update-contract.md) fixes API/schema/response types, idempotent sidecar/receipt, states/errors, gate primitive and the twelve-step installer transaction. [Update fixtures](2026-11-08-raatikdesk-examples/update-fixtures.json) are mandatory test inputs. In particular, use the trusted installed executable as elevated worker; do not launch the downloaded user-writable packer directly with UAC or reuse legacy taskkill scripts.

## Global Constraints

- Windows x86_64; schema1; appId `RaatikDesk`; canonical numeric three-part version.
- API `https://api.raatik.com`; initial artifact `https://drive.raatik.com/download-private/`; preserve download token, redact query from logs.
- Existing AutoFiVersion/UpdaterVersion DTOs, license rules, catalogs and default ZIP upload behavior stay unchanged.
- Normal TLS validation, SHA-256, declared-size checks; no Flutter executable path/URL, TLS bypass, embedded credentials or new signing infrastructure.
- Public check/download requires no accounting license or login; publishing requires existing `UpdaterVersions.Manage` permission.
- Startup metadata check after30s, at most once per24h; explicit About check bypasses throttle. Metadata max64KiB; at most3 HTTPS redirects.
- No install while incoming/outgoing sessions exist; no countdown, unattended install or forced disconnect. Preserve ID/server settings/history/branding and `asInvoker`.
- Exact copy «نسخهٔ جدید موجود است» and «به‌روزرسانی»; portable final action «اجرای نسخهٔ جدید». Use existing theme/RTL and 44px targets.
- Keep Rust1.75, bridge1.80.1/cargo-expand1.0.95 pins; no hbb_common edits or generated bridge commits.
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
- Test: `tests/AutoFiWebV3.Api.Tests/Features/RaatikDeskVersionTests.cs`, `tests/AutoFiWebV3.Api.SecurityTests/RaatikDeskVersionSecurityTests.cs` using existing fixtures.

**Interfaces:** `RaatikDeskVersionDto(int Schema,string AppId,string Platform,string Version,DateTimeOffset ReleaseDate,string DownloadUrl,long SizeBytes,string Sha256)`; `PublishRaatikDeskVersionCommand.Command(Guid RequestUserId,RaatikDeskVersionDto Input)` -> handler `Task<PublishResult> HandleAsync(Command,CancellationToken)`, result Guid Id/bool Created; `GetRaatikDeskVersionQuery.Query(string? Version)` -> `Task<RaatikDeskVersionDto?> HandleAsync(Query,CancellationToken)`, null means latest. Entity follows AggregateRoot<Guid>, unique `(Platform,Version)`, numeric Major/Minor/Patch columns. Fixed schema/app/platform; nonnegative int32 version components; validate host/path/size/hash. Server stores metadata, never fetches a publisher-selected URL.

- [ ] **Step 1: Write API/DB tests.** Seed separate AutoFi/updater rows and RaatikDesk2026.9.30/2026.10.1 with reversed release dates. Assertions: `Assert.Equal("2026.10.1", latest.Version)`, old AutoFi result unchanged, anonymous GET200, anonymous POST401, nonpublisher403, identical retry200, altered hash409, concurrent duplicate one row, wrong host/HTTP/version400, empty404. Re-run original license 401/403 cases. Use existing PostgreSQL fixture for uniqueness, not InMemory-only proof.
- [ ] **Step 2: Run red.** W: `rtk dotnet test tests/AutoFiWebV3.Api.Tests/AutoFiWebV3.Api.Tests.csproj --filter FullyQualifiedName~RaatikDeskVersion`; security project same filter. Expect missing route/type/assertion failure, not environment failure.
- [ ] **Step 3: Implement slice and additive migration.** Follow UpdaterVersionModule/commands and assembly EF/module discovery. Reuse `Permissions.UpdaterVersions.Manage`; map validation/conflict statuses including unique-index race. Generate via `rtk dotnet ef migrations add AddRaatikDeskVersions --project src/AutoFiWebV3.Api --startup-project src/AutoFiWebV3.Api --output-dir DatabaseConfigs/Migrations`; use existing design-time configuration, no production apply.
- [ ] **Step 4: Run green.** Both filtered test projects; apply migration to disposable database, inspect SQL for only additive table/index, run old update endpoint regressions. No production connection strings in commands.
- [ ] **Step 5: Commit W only.** Stage feature/tests/migration/snapshot; `rtk git commit -m "feat: add isolated RaatikDesk release catalog"`.

### Task UP-2: Extend existing uploader and gate release provenance

**Files:** A modify `AutoFi.Acc.UpdateUploader/Program.cs` and its csproj; create `AutoFi.Acc.UpdateUploader/RaatikDeskPackage.cs`; create `AutoFi.Acc.UpdateUploader.Tests/AutoFi.Acc.UpdateUploader.Tests.csproj` and `RaatikDeskPublishTests.cs` (net6 and existing xUnit/test SDK versions, project reference, InternalsVisibleTo). R create `raatik/verify_release_version.py`, `raatik/test_verify_release_version.py`, `raatik/README-UPDATES.md`; modify `.github/workflows/raatik-windows.yml`, `build.py` and `libs/portable/build.rs` only for consistent artifact metadata/gating. Version inputs `Cargo.toml`, `libs/portable/Cargo.toml`, `flutter/pubspec.yaml`, workflow/resource inputs change only for a separately selected real release version.

**Interfaces:** Keep `<zip-path>` default CLI. New syntax `<exe-path> --product raatikdesk --metadata <sidecar-path>`; exact sidecar/receipt/exit rules in UP-C02. Require `RaatikDesk-<version>-install.exe`. `RaatikDeskPackage.Validate(string path)->RaatikDeskPackage` returns Path/Version/Length/Sha256 after PE validation. Config defaults and environment names are fixed in UP-C02. `verify_release_version.py --version X.Y.Z --exe <packed-path> --runner <native-runner-path>` checks all source versions and both PE/runtime versions. Also create `raatik/generate_payload_manifest.py` and `raatik/test_payload_manifest.py`; generate the exact payload manifest defined in UP-C02 before packing. No mutable upload-time timestamp.

- [ ] **Step 1: Write fake-HTTP/PE and Python tests.** Assert default AutoFi ZIP routing unchanged; RaatikDesk routes exclusively to new site/catalog; wrong brand/x64/version rejected before upload. `Assert.Equal(0, registrationCalls)` on local-vs-Drive hash/size mismatch; final upload failure exits nonzero; registration retry is idempotent. Inject delay to test429 retry without real65s waits. Assert logs contain no auth body/token/query; Python mismatch of each source/resource fails, matching normalized version passes.
- [ ] **Step 2: Run red.** A `rtk dotnet test AutoFi.Acc.UpdateUploader.Tests/AutoFi.Acc.UpdateUploader.Tests.csproj`; R `rtk proxy python raatik/test_verify_release_version.py`. Expected absent product branch/validator/gate.
- [ ] **Step 3: Implement product branch, reuse chunk/retry/login flow.** Do not copy the upload engine. Pass product through completion/registration, compare final Drive size/checksum against local values before POST, retain permanent URL rather than expiring S3 redirect. RaatikDesk uses certificate-validating HTTP clients, not CreateInsecureHttpClient. Redact response URLs/secrets in new branch. Keep original ZIP validator/routing unchanged. Add only small HTTP/delay test seams.
- [ ] **Step 4: Wire gate and run green.** After final install EXE packaging and before workflow artifact upload, run verifier plus existing icon/UAC gates. Run new tests. README gives explicit uploader command and deployment order; CI building does not auto-publish. Never modify artifact after its verified hash. Actual version selection/CI dispatch remain release actions.
- [ ] **Step 5: Commit each repository separately.** A `feat: publish RaatikDesk through existing release uploader`; R `build: verify RaatikDesk release version consistency`. No secrets, EXE or automatic version bump.

### Task UP-3: Trusted download and cross-process installation guard

**Files (R):** create `src/raatik/updates.rs`, `src/raatik/update_gate.rs`, `src/raatik/update_install.rs`, `src/raatik/update_tests.rs`; reuse `src/raatik/mod.rs` from HI-1. Modify `src/updater.rs`, `src/ipc.rs`, `src/server/connection.rs`, `src/client/io_loop.rs`, `src/port_forward.rs`, `src/platform/windows.rs`, `src/core_main.rs`, `libs/portable/src/main.rs`. Gate acquisition is owned by transport lifetime per UP-C05, not a temporary lock inside Client::start. Add packer tests in its Rust module.

**Interfaces:** `ReleaseMetadata` matches UP-1; exact `UpdateState` and all nine states including `applying`/installationKind are defined in UP-C03. `UpdateService::check(force:bool)->Result<UpdateState,UpdateError>`, `download(version:String)->Result<UpdateState,UpdateError>`, `cancel()->Result<(),UpdateError>`, `state()->UpdateState`, `apply(token:String)->Result<(),UpdateError>`. download returns after starting the job. Service owns path/metadata/token; never accepts Flutter path/URL. Error variants and limits are fixed in UP-C04.

`try_acquire_install_lease(scope:&UpdateScope)->Result<InstallLease,UpdateError>` and `acquire_connection_lease(scope:&UpdateScope)->Result<ConnectionLease,UpdateError>` use the exact file/ACL/LockFileEx protocol in UP-C05. The elevated worker owns the exclusive lock; no lock inheritance or service-held lock through service shutdown. IPC reports protocol/status only. Unknown/legacy processes fail closed; all session admission holds shared lifetime leases.

- [ ] **Step 1: Write Rust parser/downloader/lease tests.** Numeric newer comparison, wrong schema/app/platform/hash/size and >65536-byte metadata rejected. Fake HTTPS fixture: valid Drive→object-store redirect works, fourth redirect/HTTP/private/loopback/link-local fails, no auth headers forwarded, download query preserved; truncated/oversized/hash mismatch/cancel never yields token. Real second-process helper: connection wins before apply => `ActiveConnections` and zero installer calls; install lease wins => connection receives retryable updating state; owner crash unlocks. Replacing verified file before launch must be denied. Inject clock/network/launcher, no real production requests.
- [ ] **Step 2: Run red.** R `rtk cargo test --features flutter --lib raatik::update_tests`; expected missing contract/behavior. Missing LLVM/vcpkg/bridge is recorded separately.
- [ ] **Step 3: Implement bounded state/download.** Reuse existing HTTP/runtime/sha2 utilities; enforce spec URL/redirect rules and normal TLS, .part then atomic verified rename. Protect update directory to current user/admins. Never trust cache by length alone. Persist last successful check time in existing config style; errors leave app usable. Custom-client generic `download-new-version`/`update-me` URL/path bypasses must be guarded when UP-4 integrates; preserve upstream non-custom behavior.
- [ ] **Step 4: Implement and verify each UP-C06 substep in order.** Trusted current EXE elevation → protected copy/API hash verification → extract-only packer → payload inventory → worker-held gate/protocol check → backup/journal → graceful process/service stop → per-file replace → rollback or READY/relaunch. Use explicit signatures/CLI/pipe contracts in UP-C05/C06; no legacy taskkill/update_to shortcut. Add every fault test listed in UP-C08, then run root Rust tests and `rtk cargo test --manifest-path libs/portable/Cargo.toml`. Each substep must have its check before the next one. Native UAC/recovery evidence remains IN-1.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: verify RaatikDesk downloads and guard installation"`; review no arbitrary execution or forced session-kill bypass in custom flow.

### Task UP-4: Explicit update UI and installed/portable behavior

**Files (R):** create `flutter/lib/raatik/update/update_controller.dart`, `update_panel.dart`, `flutter/test/raatik_update_test.dart`; modify `src/flutter_ffi.rs`, `src/common.rs` custom-client check branch, `flutter/lib/desktop/pages/desktop_home_page.dart`, `flutter/lib/desktop/pages/desktop_setting_page.dart`, `flutter/lib/desktop/widgets/update_progress.dart`, `src/lang/fa.rs`; use English fallback keys from UP-C04/C08, no speculative translation edits. Reuse UP-3 backend.

**Interfaces:** FFI `raatik_update_check(force:bool)->Result<String,String>`, `raatik_update_download(version:String)->Result<String,String>`, `raatik_update_state()->String`, `raatik_update_cancel()->Result<(),String>`, `raatik_update_apply(token:String)->Result<(),String>`; state JSON/error codes from UP-3. Dart `RaatikUpdateController` exposes `ValueListenable<UpdateSnapshot> state`, `Future<void> check({bool force=false})`, `download()`, `cancel()`, `apply()`, and synchronous `void dispose()`. Backend owns token; widgets see state/actions, not file paths. Generate bridge with existing pinned workflow command.

- [ ] **Step 1: Write widget tests.** `available_shows_owner_copy`, `startup_metadata_only`, `download_never_auto_applies`, `session_blocks_apply`, `idle_requires_new_click`, `cancel_preserves_app`, `offline_retry`, `portable_launch_label`. Assert exact Persian labels; ready+60s => `expect(applyCalls,0)`; active blocks install with reason; becoming idle still0 until click; About bypasses24h. MSI gives unsupported-installation explanation. Keyboard action and480x680/RTL no overflow.
- [ ] **Step 2: Run red.** Flutter `rtk proxy fvm flutter test test/raatik_update_test.dart`; root Rust filter from UP-3. Expect missing state/controller behavior.
- [ ] **Step 3: Integrate Home/About and explicit actions.** At30s check metadata only; network failure does not show a blocking startup dialog. About exposes current version/check/error/retry. Banner only for newer validated metadata. Download click gives progress/cancel; ready requires another explicit apply action; remove custom flow's existing submitTimeout5 auto-install. If active, keep ready awaiting another click after idle. Poll download state only while observed, dispose timers; do not route through upstream website.
- [ ] **Step 4: Implement portable distinction and run green.** Installed EXE uses guarded updater. Portable stores the verified packed EXE persistently under user data and launches explicitly with `--noinstall` and the same app identity/profile; bare execution of `-install.exe` enters setup in both packer and core_main. Never silently install a service or overwrite an arbitrary original path. Test that launcher receives `--noinstall`, no setup/--update route is reached, and filename changes do not change profile resolution. MSI unsupported and failed update preserve old executable. Run Flutter/Rust/packer tests. On disposable Windows installed/portable systems: actual UAC denial, active incoming/outgoing race, corrupted download, restart version/ID/server/history preservation and portable no-service creation; capture artifact hashes/results in IN-1.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: add explicit RaatikDesk update notification and action"`.

## Deployment order and handoff

1. After explicit release authorization, deploy additive W migration/endpoints, authorize existing publishing account, provision Drive site `raatikdesk-updates` through current administration.
2. Choose real release number; build and pass version/branding/icon/UAC gates; publish final verified EXE through extended uploader with existing secure credentials. Metadata registration follows complete upload/hash checks.
3. Verify public metadata, permanent-link→object-store chain, TLS/hash and unchanged old AutoFi license/self-updater endpoints from clean clients. Evidence redacts capability query.
4. Manually deliver the first update-enabled build: existing custom clients currently return early from update checks. Test a subsequent higher version on isolated installed/portable machines before wider distribution.

No new host or signing-key decision is pending. API deployment, vault provisioning, account permission, selected version and native acceptance are release prerequisites, not completed work.

## Self-review

UP-1 isolates catalog/types; UP-2 verifies publication; UP-3 verifies download and connection/file races; UP-4 enforces consent/native behavior. All Review Focus items have tests and native acceptance owners. No accounting-license dependency, new dashboard or generic product framework. Hash/TLS trusts the authorized API/publisher; compromise of that service is outside this V1 guarantee.
