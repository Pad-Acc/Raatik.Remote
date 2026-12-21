# RaatikDesk Delivery Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver the owner-endorsed native Windows UI, correct adaptive display, local support history and explicit Raatik updates without losing existing behavior.

**Architecture:** Three subsystem plans share the native Flutter shell and existing Rust session engine. UI/geometry can ship independently; history adds local Rust persistence and Flutter screens; update reuses AutoFi's uploader/API/Drive infrastructure with an isolated catalog and a guarded native installation flow.

**Tech Stack:** Existing Rust, Flutter, flutter_rust_bridge, Windows APIs, serde_json and sha2; existing WebV3 API/EF Core and AutoFi net6 uploader; pinned `shamsi_date: 1.1.1` for real Jalali formatting only.

**Spec:** [Product design](../specs/2026-11-08-raatikdesk-core-ui-history-update-design.md), plus the mandatory detailed contracts below. Read [prototype handoff](../../../raatik/design/prototypes/2026-11-08-core-ui/README.md) and open the saved HTML before coding.

## بستهٔ الزامی برای ایجنت پیاده‌ساز

در بازبینی 2026-11-08، به درخواست مالک تصمیم‌های اجرایی و نمونه‌ها تکمیل شدند. این فایل به‌تنهایی کافی نیست؛ هر تسک باید قرارداد مربوط و نمونه‌هایش را بخواند:

| تسک‌ها | قرارداد دقیق | نمونه |
|---|---|---|
| UI-1 تا UI-4 | [چیدمان، callbackها، مجوزها و هندسه](../specs/2026-11-08-raatikdesk-ui-contract.md) | HTML محفوظ + geometry و code examples |
| HI-1 تا HI-3 | [schema، storage، lifecycle، FFI و خطاها](../specs/2026-11-08-raatikdesk-history-contract.md) | history-fixtures.json |
| UP-1 تا UP-4 | [API، uploader، state machine، gate و transaction نصب](../specs/2026-11-08-raatikdesk-update-contract.md) | update-fixtures.json |
| IN-1 و آماده‌سازی | [دستور اجرای قطعی و ترتیب تحویل](../specs/2026-11-08-raatikdesk-executor-contract.md) | acceptance-cases.json |

[پوشهٔ نمونه‌ها و دستور اعتبارسنجی](2026-11-08-raatikdesk-examples/README.md) شامل32 سناریوی بصری و20 سناریوی عملکردی مشخص است. نمونه‌ها تست محصول نیستند؛ وضعیت پذیرش همگی not-run است.

اولویت: آخرین دستور مالک → قراردادهای تفصیلی این جدول → design محصول → task outline → HTML برای ظاهر. پیاده‌ساز مجاز نیست storage، API، مقادیر زمانی، سیاست خطا/مجوز، مسیر نصب، اجزای UI یا معیار پذیرش دیگری انتخاب کند. تغییر واقعی سورس که قرارداد را ناممکن می‌کند باید با مسیر/شاهد گزارش شود؛ جایگزین خودسرانه مجاز نیست. فقط شیوهٔ نوشتن بدنهٔ کدِ مطابق قرارداد باقی می‌ماند. شمارهٔ release و credential محیط ورودی مالک‌اند، نه تصمیم ایجنت.

## Global Constraints

- Spec section 4 applies to every task: Windows x86_64; Rust 1.75; bridge generator 1.80.1; cargo-expand 1.0.95; Flutter 3.22.3 local/bridge and 3.24.5 release; native `asInvoker`; no hbb_common submodule edits; no production changes during planning.
- Base inspected: `fdf4b9e66` on `raatik/ui-numbers-rtl`. Recheck HEAD and existing changes at execution time. Owner-requested prototype/AGENTS/SCREENS changes are intentional; preserve them.
- Preserve existing authorization, incoming/outgoing-only modes, server configuration and supported identifier forms. HTML examples are not replacements for production rules.
- No secret values in docs, commands, screenshots, Git or logs. Reuse existing secure publication credentials; no new release-signing infrastructure in V1.

## Review Focus

1. A 150% DPI window dragged to a 100% monitor must show complete remote edges and correct clicks — UI-3 and IN-1 native matrix.
2. Another connection starts between download and install; neither connection may be killed — UP-3/UP-4 and IN-1.
3. Two processes edit/checkpoint the same session; both elapsed time and note must survive — HI-1/HI-3.
4. A restricted incoming-only build must not regain outgoing/settings capabilities through the new shell — UI-1/UI-2.
5. A portable launch/UAC cancellation must not alter identity or erase history — UP-3/UP-4 and IN-1.

## Plan map and order

| Order | Plan | Tasks | Independently testable result |
|---|---|---|---|
| 1 | [UI and adaptive display](2026-11-08-raatikdesk-ui-adaptive.md) | UI-1…UI-4 | Native layout and correct measured viewport; #800 evidence |
| 2 | [Local history](2026-11-08-raatikdesk-local-history.md) | HI-1…HI-3 | Persistent outgoing session list with optional notes |
| 3 | [Raatik updates](2026-11-08-raatikdesk-updates.md) | UP-1…UP-4 | AutoFi-compatible publication chain and explicit verified update flow |
| 4 | Integration below | IN-1 | Native acceptance and handoff package |

Recommended execution: sequential tasks with a fresh task-scoped reviewer, then full-branch review. Shared shell/FFI/session boundaries make parallel edits to these files unnecessary. No implementer/reviewer model was selected in this conversation. Do not assume preferences from another project.

## Execution preparation

- [ ] Inventory Git status and submodule state. Create an execution branch/isolation only under the chosen execution workflow; do not drop the preserved prototypes or unrelated edits.
- [ ] Read AGENTS.md, spec and relevant plan. Record baseline commit, Flutter/Rust versions and existing test failures in `docs/superpowers/evidence/2026-11-08-raatikdesk/baseline.md`.
- [ ] From `flutter/`, use the pinned SDK (`fvm flutter` where FVM is available). Confirm generated bridge artifacts are present; if absent, generate using the exact command/pins in `.github/workflows/raatik-check.yml`, without committing generated output.
- [ ] Run focused existing Raatik widget tests and existing updater/config tests before changing those areas. A missing SDK/native dependency is a recorded environment blocker, not a product test failure. Do not upgrade dependencies to disguise baseline failure.

Commands in subsystem plans assume `rtk` prefix per RTK.md. Flutter commands run in `flutter/`; Rust/Python commands run at repository root. Use the already resolved pinned Flutter executable if FVM is unavailable. Root Rust tests require the existing bridge/LLVM/vcpkg environment; the Windows CI check job is an alternative when authorized, not proof from a local parse check.

## File structure ownership

- UI plan: existing `flutter/lib/raatik/` components plus new `navigation/app_shell.dart` and `remote/viewport_geometry.dart`; page glue remains in the current desktop files.
- History plan: new `src/raatik/{mod.rs,history.rs,history_store.rs,history_tests.rs}`, Flutter `raatik/history/`, and typed FFI entry points. No configuration of a server/database.
- Update plan: new `src/raatik/{updates.rs,update_gate.rs,update_install.rs,update_tests.rs}`, `flutter/lib/raatik/update/`, release-version/payload verifiers and installer/packer hooks; additive WebV3 RaatikDeskVersion feature and AutoFi uploader product branch. Exact ownership in UP-C02/C06/C08. See [current AutoFi evidence](../specs/2026-11-08-autofi-update-reference.md).
- IN-1: evidence, release checklist and final documentation links. No runtime feature hidden inside a documentation task.

## Task IN-1: Native acceptance and release handoff

**Files:**
- Create: `docs/superpowers/evidence/2026-11-08-raatikdesk/acceptance.md`
- Create: `docs/superpowers/evidence/2026-11-08-raatikdesk/release-checklist.md`
- Modify: `raatik/design/DESIGN-SYSTEM.md`, `raatik/design/SCREENS.md`, prototype README (implemented status only after evidence), `.github/workflows/raatik-check.yml`
- Tests: all subsystem suites; existing `raatik/test_verify_windows_icons.py`, `raatik/test_verify_manifest_uac.py`, native two-device acceptance.

**Interfaces:**
- Consumes: UI-1 shell, UI-3 viewport contract, HI-3 repository screen, UP-1/UP-2 catalog/publication and UP-3/UP-4 guarded update controller.
- Produces: exact tested commit/artifact hash, visual evidence and pass/fail/blocked rows; a release is not declared shipped by these documents alone.

- [ ] **Step 1: Create the acceptance matrix before testing.** Rows: all eight surface categories in spec §8, window/DPI/language/theme matrix, incoming/outgoing-only policies, all outgoing connection types, same-peer concurrent sessions, reconnect, crash, update while active, corrupt update, UAC denial, portable relaunch and preservation of ID/server settings/history. Initial status is `not-run`; every passing row needs command/log or screenshot plus artifact hash.
- [ ] **Step 2: Run targeted suites together.** `rtk cargo test --features flutter --lib raatik`; `rtk proxy python raatik/test_verify_release_version.py`; `rtk proxy python raatik/test_verify_windows_icons.py`; `rtk proxy python raatik/test_verify_manifest_uac.py`. From Flutter, run `rtk proxy fvm flutter test` against the `raatik_*` files named in all three plans and existing identifier/RTL/service-gate suites. Run WebV3 catalog/security and AutoFi uploader tests specified in UP-1/UP-2 from their own repositories. Expected: no introduced failures; baseline failures identified separately. Ensure CI checks cover the actual execution branch rather than relying on current branch filters.
- [ ] **Step 3: Validate a native candidate.** Use the existing manual `raatik-windows` workflow only when execution/release authorization covers dispatch. Run icon/UAC/branding/version gates against the built EXE. On two Windows devices test corners and clicks at 100/125/150/200% DPI, fullscreen/resize/display switching; keep screenshots under the evidence directory without customer information. A one-machine/mock pass cannot close #800.
- [ ] **Step 4: Exercise data and update preservation.** Create real test history+note, record safe test configuration/identity checks without secrets, update using the fixture API/Drive chain on isolated machines, restart and verify executable version and preserved data. Repeat canceled/UAC-denied/truncated/tampered download and active incoming/outgoing sessions; old app remains usable. Portable path must not install a service. After authorized deployment verify production API/Drive/redirect reachability and unchanged AutoFi endpoints; redact all capability-link queries in evidence.
- [ ] **Step 5: Close coverage and hand off.** Update design docs to match the implemented native screenshots, list remaining manual failures/blockers, link each issue requirement to its passing evidence. Do not mark an unrun row passed, publish artifacts, push, or close GitHub issues merely because the plan was completed. Commit only this task's docs/CI changes with `docs: record RaatikDesk native acceptance` after reviewing the diff.

## Release prerequisites and boundaries

The existing API and Drive hosts are established from current source. Release needs the additive catalog deployment, a `raatikdesk-updates` vault site, authorized existing publishing credentials, a chosen real version and native acceptance. No new host/key decision is pending and no API secret is guessed. Existing clients need a manual first upgrade. Cross-repository implementation is part of this plan, not a change already made to AutoFi or WebV3.

This package is a plan, not runtime verification or automatic implementation authorization. Only documentation links and the offline fixture self-check were run; no product test suite, native build or deployment was run while writing it.

## Self-review record

Coverage: UI/home/settings/dialogs/tools → UI-1/UI-2/UI-4; #800/input geometry → UI-3; local history/note/search/date → HI-1/HI-2/HI-3; AutoFi publication and opt-in update/branding/preservation → UP-1/UP-2/UP-3/UP-4; native evidence → IN-1. Each Review Focus item is assigned a test/QA owner. Interface names and metadata fields are defined by their producing tasks; no generated bridge file is a source edit. Twelve delivery tasks in total; runtime/backend/uploader changes await execution approval.
