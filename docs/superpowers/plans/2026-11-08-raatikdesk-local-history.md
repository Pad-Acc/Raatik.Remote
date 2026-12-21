# RaatikDesk Local History Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Keep the support worker's own successful outgoing connection history and optional notes on this computer, with search and date filters.

**Architecture:** Rust owns per-session JSON records and cross-process atomic persistence in the existing user profile. Session transport lifecycle supplies timing; Flutter reads paged snapshots and saves notes through explicit FFI calls.

**Tech Stack:** Existing Rust 1.75/serde_json/uuid/Windows locking APIs; Flutter 3.22.3 local, 3.24.5 release; FRB 1.80.1; pinned `shamsi_date: 1.1.1` for Jalali dates.

**Spec:** [Design §6](../specs/2026-11-08-raatikdesk-core-ui-history-update-design.md), [delivery order](2026-11-08-raatikdesk-delivery.md), saved HTML/README referenced there.

**Binding details:** [HI-C01–HI-C07](../specs/2026-11-08-raatikdesk-history-contract.md) fixes exact schema/validation, Windows transactions, transport hooks, three FFI methods, error copy, pagination, conflict resolution and calendar behavior. Load [history fixtures](2026-11-08-raatikdesk-examples/history-fixtures.json) in the task tests.

## Global Constraints

- Windows x86_64 scope; no hbb_common submodule edits, nested Tokio runtimes or blocking file I/O on the async/UI thread.
- Current OS user's `Config::path("history/v1")`; no cloud/API/team account, LocalSystem store, backfill, automatic deletion or export UI.
- Page size 20, backend maximum 100; notes maximum 2,000 Unicode scalar values; checkpoint every 30 seconds.
- UTC milliseconds for persistence, monotonic elapsed duration; local date filters; Persian Jalali and English Gregorian display.
- Existing theme/IRANSansXFaNum/Latin identifiers, primary `#0284C7`, accent `#0891B2`; 44px targets; compact <640/medium <1200/wide >=1200; light/dark and RTL/LTR.
- Keep Rust 1.75, bridge generator 1.80.1/cargo-expand 1.0.95 pins; no generated bridge commits. Use `rtk` commands.
- History errors never disconnect remote support or fabricate successful saving. No passwords/tokens/remote paths in history.

## Review Focus

1. Concurrent note edit and timing checkpoint from separate processes preserve both writes — HI-1.
2. Crash and PID reuse do not invent an exact end time or close a different live process — HI-1/HI-2.
3. Reconnect and stale callbacks do not duplicate/close the wrong interval — HI-2.
4. Midnight/time-zone/DST and Persian-digit input select the intended local days — HI-3.
5. Corrupt/future-schema records or full disk warn without erasing existing records — HI-1/HI-3.

## Shared types and file map

Create `src/raatik/mod.rs`, `history.rs` (schema/query and timing handle), `history_store.rs` (filesystem transactions), `history_tests.rs` (test module). Register `mod raatik` in `src/lib.rs`. Update plan reuses this module, never recreates it.

`HistoryRecord` is the exact schema in spec §6, Rust snake_case and matching JSON: `schema:u32=1`, `record_id:String` UUID, `connection_type:String` in `desktop|file_transfer|port_forward|rdp|camera|terminal`, `peer_id:String`, `peer_name:String`, `started_at_utc_ms:i64`, `ended_at_utc_ms:Option<i64>`, `elapsed_ms:u64`, `checkpoint_at_utc_ms:i64`, `status:String` in `active|completed|interrupted`, `owner_pid:u32`, `owner_started_at:u64` Windows creation-time ticks, `note:String`, `note_revision:u64`. IDs are never filesystem paths supplied by the UI.

`HistoryQuery { search:String, from_utc_ms:Option<i64>, to_utc_ms:Option<i64>, offset:u32, limit:u32 }`; `HistoryPage { records:Vec<HistoryRecord>, total:u64, warnings:Vec<String> }`. Offset applies after filter/sort; manual refresh resets page zero, timer replaces the current page per HI-C05. Warnings `unreadable_records|future_schema`; root IO is an error. `HistoryError::{Io,Busy,InvalidInput,NotFound,NoteConflict,FutureSchema}` maps to exact HI-C05 codes.

### Task HI-1: Atomic store, notes and recovery

**Files:** create the Rust module/files above; modify `src/lib.rs`.

**Interfaces:**
- `HistoryStore::open(root:PathBuf) -> Result<HistoryStore,HistoryError>` creates an explicit directory; production caller supplies the existing user config path, tests a temporary directory.
- `insert(&self, record:&HistoryRecord) -> Result<(),HistoryError>`; `checkpoint(&self,id:&str,elapsed_ms:u64,at_utc_ms:i64) -> Result<(),HistoryError>`.
- `finish(&self,id:&str,elapsed_ms:u64,end_utc_ms:i64) -> Result<(),HistoryError>` is idempotent and preserves notes.
- `query(&self,q:&HistoryQuery) -> Result<HistoryPage,HistoryError>`; `get(&self,id:&str)->Result<HistoryRecord,HistoryError>`; `save_note(&self,id:&str,expected_revision:u64,note:&str) -> Result<HistoryRecord,HistoryError>` increments note revision only when normalized text actually changes.
- `recover_abandoned(&self,probe:&dyn OwnerProbe) -> Result<usize,HistoryError>`; `OwnerProbe::state(pid:u32,started_at:u64) -> OwnerState` with `Alive|Dead|Unknown`. Only Dead becomes interrupted; exact end stays null.

- [ ] **Step 1: Add isolated Rust tests.** Fixtures produce valid schema1 records and an explicit temporary root; no real profile access. Tests `note_survives_checkpoint`, `note_revision_conflict`, `two_process_writers`, `dead_owner_keeps_lower_bound`, `unknown_owner_is_not_dead`, `future_schema_preserved`, `corrupt_sibling_does_not_hide_good_record`, `failed_replace_keeps_previous_record`. Key assertions:
  ```rust
  assert_eq!(saved.note, "پیگیری فردا");
  assert_eq!(saved.elapsed_ms, 30_000);
  assert_eq!(saved.note_revision, 1);
  assert!(matches!(stale_save, Err(HistoryError::NoteConflict)));
  assert_eq!(recovered.status, "interrupted");
  assert_eq!(recovered.ended_at_utc_ms, None);
  ```
  Spawn the current test executable with an exact helper-test filter and a temporary root environment variable for `two_process_writers`; a thread-only Mutex test is insufficient. Test emoji counts using `.chars().count()`, including 2000 accepted/2001 rejected and blank note clearing.
- [ ] **Step 2: Run red.** Root: `rtk cargo test --features flutter --lib raatik::history_tests`; expect absent types/behavior, not missing native build prerequisites (record those separately).
- [ ] **Step 3: Implement store transaction boundaries.** One JSON file per UUID; stable separate lock file per record via Windows LockFileEx, write same-directory uniquely named temp, flush, atomic replace using existing Windows API, release lock by RAII. Read-modify-write all mutable fields under the same lock; never delete the old record first. Future schema remains untouched; omit unreadable records with warnings. Validate UUID, limits, UTC interval and schema. Sort newest start then UUID; normalize search digits/Arabic yeh/kaf without changing display values. Run disk work via spawn_blocking at callers, not nested runtimes.
- [ ] **Step 4: Run green.** Same command, including real two-process test and simulated full-disk/rename failure through a test-only file-operation fault seam. Verify failed writes leave previous bytes intact and temporary failures do not empty the store.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: persist local RaatikDesk session history"` after staging only module and tests.

### Task HI-2: Record actual authenticated transport intervals

**Files:** modify `src/raatik/history.rs`, `src/raatik/history_tests.rs`, `src/client/io_loop.rs`, `src/port_forward.rs`. Do not add recording hooks to the shared Session handle_peer_info or Flutter on_connected callbacks; exact ownership is HI-C04.

**Interfaces:**
- `HistoryInterval::start(store:Arc<HistoryStore>, peer_id:String, peer_name:String, connection_type:String, owner:OwnerIdentity) -> Result<HistoryInterval,HistoryError>` captures wall-clock start and Instant internally; exposes `record_id(&self)->&str`, `checkpoint(&self)->Result<(),HistoryError>`, `finish(&self)->Result<(),HistoryError>`. Test-only constructor accepts controlled wall and monotonic clocks.
- Remote owns `history_interval:Option<(u32,HistoryInterval)>` and `history_round:u32`; session clones do not independently record. Port-forward/RDP returns private `AuthenticatedForward { stream:Stream, history:Option<HistoryInterval> }` and run_forward owns it. HI-C04 defines lifecycle and later admission-lease integration.
- Failure surface: shared local warning state read by HI-3; start/checkpoint errors are reported there and logged without peer secrets, never returned as a remote-disconnect error.

- [ ] **Step 1: Write lifecycle tests.** `unauthenticated_transport_has_no_history`, `duplicate_peer_info_one_record`, `stale_disconnect_leaves_new_round_active`, `reconnect_excludes_wait_time`, `port_forward_logs_each_authenticated_transport`, `drop_or_error_finalizes_interval`, `wall_clock_rollback_keeps_elapsed`. Assertions: records count 0 before PeerInfo, 1 after duplicate same-round success, 2 after reconnect; second stays active after old-round close; 30 seconds connected + 60 seconds offline + 20 seconds reconnected yields durations `[20000,30000]`, not 110000. Same peer in two real transports yields two distinct UUIDs. Failed login/canceled approval yields none.
- [ ] **Step 2: Run red.** `rtk cargo test --features flutter --lib raatik::history_tests`; expect new lifecycle assertions fail.
- [ ] **Step 3: Hook lifecycle once per transport.** Start on successful LoginResponse PeerInfo, not connection_ready or button click. Guard duplicate successful callbacks with round state. Checkpoint every 30 seconds without holding session locks across await. Finish through the common accepted disconnect/finalizer, including early error/close; `Session::close()` alone is not enough. Port-forward `connect_and_login`/`run_forward` and RDP need their raw transport lifetime hooked; listen socket lifetime is not connection time. Share interval across views of the same transport. Recover confirmed dead owners on store startup and refresh; do not mark live slow processes dead based on heartbeat age.
- [ ] **Step 4: Run green.** Same command and existing session/connection tests affected by the hook. IN-1 tests desktop, file transfer, port forward, RDP, camera, terminal and abrupt process death on Windows; record any unavailable mode as blocked, not passed.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: track authenticated outgoing connection intervals"` after staging scoped files.

### Task HI-3: Searchable history, dates and optional notes

**Files:**
- Modify: `src/flutter_ffi.rs`, `src/raatik/mod.rs`, `flutter/pubspec.yaml`, tracked `flutter/pubspec.lock`, UI-1 shell integration in `flutter/lib/desktop/pages/desktop_tab_page.dart`
- Create: `flutter/lib/raatik/history/history_repository.dart`, `history_page.dart`, `history_note_dialog.dart`
- Test: create `flutter/test/raatik_history_test.dart`, `flutter/test/raatik_history_dates_test.dart`; extend Rust history tests for FFI validation.
- Localized strings: `src/lang/fa.rs` using the exact HI-C05 copy and English fallback keys; do not edit translation template or churn other languages. `en.rs` only for an explicit English display override, not duplicate English keys.

**Interfaces:**
- FFI `pub fn raatik_history_query(query_json:String)->Result<String,String>`, `pub fn raatik_history_get(record_id:String)->Result<String,String>`, and `pub fn raatik_history_save_note(record_id:String,expected_revision:u64,note:String)->Result<String,String>`; HI-C05 defines exact wire/error behavior. Use FRB asynchronous worker execution for blocking calls.
- Dart `abstract class HistoryRepository { Future<HistoryPage> query(HistoryQuery query); Future<HistoryRecord> get(String recordId); Future<HistoryRecord> saveNote(String recordId, int expectedRevision, String note); }`; FfiHistoryRepository decodes exact JSON, fake repository test-only. `RaatikHistoryPage({required HistoryRepository repository})` supplies UI-1 history slot.
- `localDateRange(HistoryDateFilter filter, DateTime now)->({DateTime? fromUtc,DateTime? toUtc})`, enum `all|today|yesterday|lastSevenDays`. Construct local calendar midnights, then convert each to UTC; do not subtract fixed 24h across DST. Persian display uses shamsi_date1.1.1; note validation uses `runes.length`.

- [ ] **Step 1: Add widget/date/bridge tests.** Fake repository records queries and controllably resolves futures. Assert Persian `۱۲۳` search reaches normalized match, newest first, page limit20, no duplicates on refresh, stale slow-search response cannot replace newer query. Test empty/loading/error/partial-warning states; failed save stays open; Cancel does not call save; revision conflict does not overwrite; stored note survives reopening. Date assertions cover inclusive start/exclusive next midnight, yesterday across month/year boundary, last7 includes today and previous6 local days, all has null bounds. Assert a known Jalali conversion from library fixtures and English Gregorian; durations don't use wall-clock subtraction.
- [ ] **Step 2: Run red.** `rtk proxy fvm flutter test test/raatik_history_test.dart test/raatik_history_dates_test.dart`; root Rust history filter for invalid JSON/oversized note. Expect absent page/adapter behavior.
- [ ] **Step 3: Implement bridge and native screen.** Regenerate bridge using pinned repo workflow (do not hand-edit generated files). Add only pinned calendar dependency, resolve under both required Flutter SDKs. Layout matches preserved mock: list newest first, search/date filter, status/date/duration and optional note action. Never read recent-device cache as historical sessions. Refresh on page focus/manual retry and every30s while visible for active rows; cancel timer on dispose, preserve search, reset pagination on changed filter. History remains readable offline and hidden where outgoing is forbidden. No server audit `send_note()` calls.
- [ ] **Step 4: Run green.** Both new Flutter tests, Rust history tests and UI-1 navigation tests; verify disk-full warning, unknown end lower-bound copy and 2000/2001 scalar limits. Native check two simultaneous windows and restart with note preserved in IN-1.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: add local connection history and notes UI"` after reviewing bridge source and dependency lock changes only.

## Self-review

Schema, store and bridge field names match. HI-1 covers integrity/concurrency; HI-2 covers all successful outgoing types and crash lifecycle; HI-3 covers display/search/calendar/notes and visible failures. No team reporting, history migration from recent peers, retention deletion or cloud sync is introduced. Native lifecycle/DST environment evidence is retained in IN-1.
