# RaatikDesk core UI, local history and update design

Date: 2026-11-08. Status: owner-approved product direction and visual references; engineering decisions now specified for implementation-plan review, not independently approved runtime behavior. No implementation or deployment is authorized by this document.

Mandatory detailed contracts: [UI](2026-11-08-raatikdesk-ui-contract.md), [history](2026-11-08-raatikdesk-history-contract.md), [updates](2026-11-08-raatikdesk-update-contract.md), [executor](2026-11-08-raatikdesk-executor-contract.md). These close the engineering choices in this overview and govern exact signatures, error codes, state transitions and examples.

## 1. Intent and authority

Make the actual Windows Flutter client as clear and consistent as the owner-endorsed HTML mockups, while fixing adaptive display and adding useful local support history and opt-in updates.

Sources, in order: direct owner decisions in this conversation; [preserved reference and decisions](../../../raatik/design/prototypes/2026-11-08-core-ui/README.md); [core-pages-v2.html](../../../raatik/design/prototypes/2026-11-08-core-ui/core-pages-v2.html); [history-update-v1.html](../../../raatik/design/prototypes/2026-11-08-core-ui/history-update-v1.html); current source; older [design system](../../../raatik/design/DESIGN-SYSTEM.md) and [screen inventory](../../../raatik/design/SCREENS.md). Mock interaction shortcuts do not override real behavior or security.

Requests: [AutoFi #800](https://github.com/Pad-Acc/AutoFi/issues/800) and [AutoFi #824](https://github.com/Pad-Acc/AutoFi/issues/824). Both were open when read in this conversation. Issue attachments could not be retrieved; do not claim parity with every DarsanDesk feature shown in its screenshot.

## 2. Confirmed scope

- Redesign all main Windows surfaces, retaining Flutter and the existing remote engine.
- Home: receive support, connect to a customer, recent devices and accurate service state.
- Settings: existing sections and controls, progressively disclosed without losing capabilities.
- Remote session: usable toolbar and complete adaptive image, including correct input coordinates.
- Connection/authentication/permission/error dialogs, chat and file-transfer presentation receive the same visual treatment. Preserve their actual behavior.
- Local unified history of the support worker's own outgoing connections on the same computer; newest first; search customer/device and filter dates; optional editable session note.
- Record start, end and duration automatically for successful connections.
- Show exactly «نسخهٔ جدید موجود است» and a «به‌روزرسانی» action. Installation requires the user's choice.
- Use the same update publication infrastructure as AutoFi, as explicitly requested by the owner after the initial design. See [live-source investigation](2026-11-08-autofi-update-reference.md).
- Keep the visual reference files discoverable to future implementers.

No cloud history, team-wide report, login requirement, synchronization, billing, export/delete UI, telemetry, engine replacement, protocol changes or mobile/macOS/Linux redesign is requested. Do not remove existing non-Windows functionality while changing shared code.

## 3. Approaches and selection

History presentation: (A) one chronological list with search/date filter, selected by the owner; (B) history reached through each customer's page, rejected in favor of easier daily review. Central reporting was excluded by the owner in favor of local history. Notes are optional, not a compulsory end-session dialog.

Updates: the owner chose notification + explicit action over unattended installation. Reuse verified parts of the existing downloader/Windows installer behind a Raatik-owned release contract; enabling the upstream RustDesk auto-updater is not acceptable.

UI: the owner expanded the initial history prototype to all main screens and endorsed the expanded reference. Proposed implementation approach is a shared native shell/theme plus focused page changes. Merely recoloring existing nested layouts would not deliver the approved structure; replacing Flutter or the remote engine adds migration risk without serving the request.

Storage (engineering choice): per-session JSON records in the existing user's Raatik config directory, with cross-process locking and atomic replacements. This uses current Rust/Windows facilities, requires no DB service or native database dependency, and is independently recoverable. SQLite is not selected: the listed Flutter `sqflite` dependency is not evidence of configured Windows persistence. If measured query latency becomes a problem, add an index rather than silently discarding records.

## 4. Global constraints

- Ship scope: Windows x86_64 Flutter client; preserve other targets through guards and shared-code regression checks.
- Keep current Rust 1.75, bridge generator 1.80.1 and cargo-expand 1.0.95 pins. Flutter local tests/bridge: 3.22.3 (`flutter/.fvmrc`); Windows release workflow currently uses 3.24.5. Do not silently unify or upgrade them.
- Use existing IRANSansXFaNum and Latin identifier styles, RTL helpers, theme tokens and permission checks. Primary `#0284C7`, accent `#0891B2`; no new global branding.
- Minimum control target 44 logical pixels; existing grouped toolbar exceptions 36. Compact <640, medium 640–1199, wide >=1200 logical pixels. Preserve light/dark and Persian/English behavior.
- Preserve hostname/IP/relay-suffix identifier support; mock 9-digit validation is not a product rule.
- Main Windows executable remains `asInvoker`; elevate only existing privileged operations. Preserve service and connection-manager launch behavior.
- Do not commit generated FFI files, credentials, downloaded installers or temporary test output. `libs/hbb_common` is a Git submodule; this plan does not modify it.
- No production changes, CI release dispatch, version bump or push during planning. Execution and release remain separate authorized actions.

## 5. UI and adaptive geometry contract

Implement a common home/history/settings navigation surface; keep native window chrome, resizing, multi-window sessions and existing deep links. Incoming-only/outgoing-only/disabled-settings policies continue to govern availability. History is visible only when outgoing connections are supported. Disabled network service does not disable reading local history/settings.

Home retains both support roles without adding a role/account switch. Separate recent-device browsing from the connect form; support empty/loading/error states. Settings preserve each current option and its immediate-save/explicit-save semantics. The prototype's global Save button must not invent persistence behavior. All existing toolbar actions remain accessible, with overflow grouping at narrow sizes and permission reasons for disabled actions.

Desktop viewport is the measured image area after native chrome and the visible toolbar, not a second estimate from the whole window. Keep the toolbar outside that area. Adaptive scale is `min(viewport.width / remote.width, viewport.height / remote.height)` in one consistent logical coordinate space. Center without cropping. Pass the same viewport to canvas and input models before recomputing scale; skip zero/nonfinite geometry. Fullscreen, toolbar visibility and display changes invalidate measurement. Preserve original/custom scale modes, multi-monitor origins, scrolling, mouse/cursor transforms and relative-input mode.

Fit-to-window cannot guarantee unchanged text detail when a large screen is shrunk. Do not lower remote resolution or codec quality automatically as a workaround for #800. Validate real corner pixels and pointer positions, not just the pure scale formula.

Coverage includes main app, settings, remote toolbar, receiving connection manager, credential/error dialogs, chat and file-transfer surfaces. Existing terminal/print/plugin pages keep functionality and inherit common theme where used; no new features or protocol redesign.

## 6. Local history contract — fixed engineering decisions for plan review

Storage scope is the current OS user's existing Raatik profile (`Config::path("history/v1")`), not a shared machine-wide account or LocalSystem profile. Preserve this data through update. No automatic retention deletion. History starts with the new feature; recent-device files cannot reconstruct prior durations.

Record outgoing authenticated connections for all currently supported connection types: desktop, file transfer, port forward, RDP, camera and terminal. Each successful transport interval gets a unique record; reconnect creates a new interval, so waiting/offline time is excluded. Multiple UI views of the same transport do not create duplicate records. A standalone file-transfer connection is its own row; clipboard/file actions inside an existing connection do not become additional sessions. Failed login, canceled approval and transport-only `connection_ready` do not start a record. Display connection type as secondary information when it is not desktop.

Persist the start after successful authentication (`LoginResponse::PeerInfo` path), checkpoint elapsed monotonic time every 30 seconds, and finish on every normal/error close. Display timestamps in the user's local time; store UTC milliseconds and measure elapsed duration from a monotonic clock. Duration means connected time, including idle time, not active work or billable time.

Crash recovery: retain last successful checkpoint, mark an abandoned session `interrupted`, leave exact end time unknown and label duration as a lower bound. Check process ID **and creation time**; permission/identity uncertainty must not mark another running process's session finished. Owner death, not age of heartbeat alone, establishes abandonment. Duplicate/stale disconnect callbacks must never close a newer interval.

Schema 1: `record_id` UUID, `connection_type`, `peer_id`, `peer_name` snapshot, `started_at_utc_ms`, nullable `ended_at_utc_ms`, `elapsed_ms`, `checkpoint_at_utc_ms`, `status` (`active|completed|interrupted`), `owner_pid`, `owner_started_at`, `note`, `note_revision`. No passwords, tokens, remote file paths or recording content. Unknown future schema is read-only/unavailable with an explicit warning, never overwritten as empty.

Notes: optional plain text; fixed limit 2,000 Unicode scalar values, checked in Rust and Dart; empty string clears a note. Save by record UUID with optimistic note revision; conflict behavior and exact-record lookup are fixed in HI-C05. Cancel leaves persisted data unchanged. Background duration updates merge with the latest note under the same lock. Do not use the existing server-audit `send_note()` API for local notes.

Query: newest start first, UUID tie-break; pages of 20 (backend maximum 100); search aliases/IDs with Persian/Arabic digits and Persian/Arabic letter normalization; preserve original display strings. Date choices: all, today, yesterday, last 7 local calendar days including today. Filter by session start, with inclusive lower/exclusive upper UTC boundaries. Show Jalali dates in Persian and Gregorian in English. Introduce only `shamsi_date: 1.1.1` for conversion/formatting; do not invent calendar arithmetic. [Package documentation](https://pub.dev/packages/shamsi_date/versions/1.1.1) and [SDK version table](https://pub.dev/packages/shamsi_date/versions) checked 2026-11-08; resolve against pinned Flutter during execution.

Persistence failure must not terminate remote support. Surface a local-history warning and offer retry; never show a saved-success message for failed writes. Corrupt records remain preserved, other records remain readable and a warning explains omitted unreadable records. No silent empty-store reset.

## 7. Update contract — fixed engineering decisions for plan review

Use AutoFi's existing publication chain: release uploader → `https://drive.raatik.com` vault → version registration at `https://api.raatik.com` → client metadata check → download → native installation. Create an isolated `RaatikDeskVersion` catalog and `api/raatikdesk-versions` / `api/Updates/raatikdesk/latest` endpoints in AutoFi.Web.V3. Do not insert RaatikDesk EXEs into AutoFiVersion or UpdaterVersion, reuse their latest-version queries, or require an accounting license. Public metadata/download needs no user login; publication requires the existing authenticated release-administrator permission `UpdaterVersions.Manage`. Keep AutoFi's old endpoints/DTOs/license behavior unchanged. This contract is fixed for implementation-plan review; these endpoints have not been deployed.

Check on startup after 30 seconds and at most every 24 hours, plus an explicit check in About. Checking retrieves metadata only. Download/install begins only after the user clicks; no countdown, unattended scheduling or forced session termination. Installation is blocked while any incoming/outgoing connection is active, including when one begins during download. When idle again, require another explicit install action rather than a deferred surprise restart. The current version remains usable on check/download/cancel/error.

Metadata JSON uses camelCase: `schema:1`, `appId:"RaatikDesk"`, `platform:"windows-x86_64"`, canonical numeric three-part `version`, UTC `releaseDate`, `downloadUrl`, positive `sizeBytes`, lowercase 64-character `sha256`. Publication stores numeric major/minor/patch columns and selects the greatest version, not the most recently re-uploaded old build. One immutable row per version/platform; identical retry is idempotent, changed hash/size/URL conflicts. No generic multi-product framework or dashboard is needed for V1.

Extend the existing AutoFi uploader with explicit `--product raatikdesk` while retaining its default AutoFi behavior and ZIP validation. Reuse chunked upload/retry and authenticated registration; verify the EXE's brand, architecture and embedded version and compare local SHA-256/size with Drive's completion result before registering. Store the permanent Drive URL, including its download token, rather than an expiring S3 URL. Never put uploader credentials in a client or print the capability URL/query in new RaatikDesk logs. No separate signing service/key-distribution system is introduced in V1: authenticated publication, normal TLS certificate validation and SHA-256 bind the download to the trusted API catalog. This does not protect against compromise of the authorized publishing service itself.

Accept metadata only over HTTPS from `api.raatik.com` (64 KiB maximum). Initial artifact URL must use `https://drive.raatik.com/download-private/` with no credentials/fragment or traversal. Preserve the token query. Follow at most three HTTPS redirects from Drive to its object storage with no forwarded API/license/authorization headers; reject HTTP, loopback/private/link-local targets and unsupported schemes. Streaming download has declared-size enforcement and a final hash check. Do not reject valid object-storage redirects solely for changing host, and do not disable TLS validation like some legacy AutoFi code. Allow only a version numerically newer than the running executable.

Download into the restricted per-user cache defined in UP-C04, verify size/SHA256, then apply only through an opaque backend token. Flutter never supplies path/URL. The trusted installed executable is elevated as a worker, re-fetches API metadata, copies and verifies the artifact in protected staging, and runs extract-only packing before replacement. Shared/exclusive LockFileEx gate ownership and process validation are fixed in UP-C05; the worker acquires its own exclusive lock after UAC and holds it through transaction/relaunch. IPC reports status rather than holding a lock in a service that will stop. UP-C06 defines backup/journal/rollback and truthful failure states. Preserve branding/ID/server/profile/history; cancel must not uninstall the working version. Power-loss recovery limits are explicitly documented, not hidden by a success claim.

Installed EXE uses the UP-C06 worker and existing Windows helpers, not the legacy updater's broad taskkill script. The delivered EXE is a packer containing the native runner: gate both versions, hash the final packed artifact, and use fresh protected extract-only staging. Portable launches with `--noinstall` and the UP-C07 READY handshake while preserving profile; a bare `-install.exe` launch would enter setup. No silent service installation or arbitrary original-path overwrite. MSI update is disabled with the explicit unsupported-installation message.

Artifact version must match executable resources/runtime version and canonical Cargo/pubspec/workflow version after numeric normalization. Current Cargo/pubspec and workflow versions differ; close that mismatch as part of release preparation, not by adopting mock version `2026.11.08`. Actual release number is a release input.

Existing clients intentionally skip update checks; customers need a one-time manual move to the first update-capable release. Only subsequent updates can use this flow. Successful process launch is not proof of installed version; verify after relaunch.

## 8. Validation and acceptance

Each plan has focused unit/widget tests and an independent deliverable. Final native acceptance must show the approved layout at 480x680, 640x720, 1024x768 and 1366x768; light/dark; Persian/English; 100/125/150/200% DPI where applicable. Screenshots include home, settings, history, auth/permission/error dialog, remote, chat and file transfer. Overlay/input/DPI, UAC and real two-device connections require native QA; web mocks and passing widget tests do not substitute.

History tests cover duplicate events, parallel windows/processes, reconnect, crash, stale PID, time rollback, Unicode, note conflict, disk failures and date boundaries. Update tests cover malicious metadata/path/hash, Drive redirects, product isolation, canceled and truncated downloads, active-session races, UAC denial, installed/portable behavior and preservation of existing configuration/history.

End-to-end evidence and baseline failures are recorded separately. A document/link check proves only the planning package is coherent. No claim that #800 is fixed or #824 shipped until native evidence exists.

## 9. Remaining owner/release inputs

The existing API/Drive hosts are established from current source; no new host decision is pending. Before release: deploy the additive API migration/endpoints, provision vault site `raatikdesk-updates` through existing Drive administration, authorize the publishing account, select the actual release version and verify the permanent-link → object-storage download chain. Use existing secure release credential provisioning; no credentials were read or requested while planning. Production deployment and publication require separate execution authorization. Existing clients need a one-time manual first upgrade because their custom-client update checks currently return early.

The detailed contracts fix engineering decisions for the executor; any owner revision updates those contracts first. Approving the HTML's appearance alone is not native runtime acceptance. Production version/credentials remain release inputs supplied by the owner/environment, not choices delegated to the implementer.
