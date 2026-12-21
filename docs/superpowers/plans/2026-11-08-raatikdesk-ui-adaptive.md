# RaatikDesk UI and Adaptive Display Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement the endorsed native layout across the main Windows screens and fix fit-to-window geometry and pointer alignment for #800.

**Architecture:** Compose existing Flutter pages into a shared shell, retaining current controllers and native windows. Measure the actual remote-image viewport once and supply it to both canvas and input; do not replace the remote engine.

**Tech Stack:** Flutter 3.22.3 local/bridge, existing release Flutter 3.24.5, existing Raatik theme/RTL widgets, Rust 1.75 where session glue is affected.

**Spec:** [Design §§1–5,8](../specs/2026-11-08-raatikdesk-core-ui-history-update-design.md); [saved visual reference](../../../raatik/design/prototypes/2026-11-08-core-ui/README.md). Open `core-pages-v2.html` before editing.

**Binding details:** Read [UI-C01–UI-C06](../specs/2026-11-08-raatikdesk-ui-contract.md) and [examples](2026-11-08-raatikdesk-examples/README.md). Dimensions, ordering, permission predicates, callback mapping, toolbar docking and stable test keys are fixed there. This outline is not permission to choose alternatives.

## Global Constraints

- Windows x86_64 delivery; preserve non-Windows behavior with platform guards.
- Keep bridge generator 1.80.1 and cargo-expand 1.0.95; no hbb_common submodule edits or generated bridge commits.
- Primary `#0284C7`, accent `#0891B2`; existing IRANSansXFaNum/Latin digit styles; light/dark and Persian/English.
- Control targets 44 logical pixels; existing grouped toolbar exceptions 36. Compact <640, medium 640–1199, wide >=1200.
- Preserve hostname/IP/relay-suffix identifiers, permissions, service state, incoming/outgoing-only policies and `asInvoker`.
- Keep current controllers/save semantics; no role switch, new account system, protocol change or automatic resolution reduction.
- Execution commands use `rtk`; Flutter commands run in `flutter/`. Release/push is a separate action.

## Review Focus

1. Restricted builds cannot reach hidden settings sections through deep links; General/About remain available under existing policy — UI-1.
2. Long Persian text, English IDs and 200% text scale remain readable without horizontal page overflow — UI-1/UI-2.
3. Immediate-save settings do not silently turn into unsaved draft settings — UI-2.
4. Moving a remote window between monitors/DPI settings keeps edges and pointer coordinates aligned — UI-3 and IN-1 native QA.
5. Keyboard focus/escape/permissions survive restyled dialogs and tool overflow — UI-4.

## File map

New files are limited to `flutter/lib/raatik/navigation/app_shell.dart` and `flutter/lib/raatik/remote/viewport_geometry.dart`, plus task tests. Reuse existing home/settings/remote components and tokens. Modify page glue in place; do not move whole legacy pages merely to shorten files.

### Task UI-1: Native navigation and home composition

**Files:**
- Create: `flutter/lib/raatik/navigation/app_shell.dart`
- Modify: `flutter/lib/desktop/pages/desktop_tab_page.dart`, `flutter/lib/desktop/pages/desktop_home_page.dart`, `flutter/lib/desktop/pages/connection_page.dart`, `flutter/lib/raatik/home/home_layout.dart`
- Test: create `flutter/test/raatik_app_shell_test.dart`; update `flutter/test/raatik_home_layout_test.dart` and existing `raatik_responsive_matrix_test.dart` if they assert obsolete Row/Column internals.

**Interfaces:**
- Produces `enum RaatikDestination { home, history, settings }` and `RaatikAppShell({required Widget home, Widget? history, Widget? settings, required ValueNotifier<RaatikDestination> destination})`. Null pages are absent from navigation; invalid destinations fall back to home. This is navigation, not a replacement authorization layer.
- Existing `DesktopTabPage.onAddSetting` callers continue to work and select settings only when allowed. HI-3 later supplies `history`; before that there is no empty placeholder tab.

- [ ] **Step 1: Add behavioral widget tests.** Use a shell fixture with pages labelled Home/History/Settings; test all four spec sizes and both directions. Assertions:
  ```dart
  expect(find.text('History'), findsNothing); // history:null, restricted fixture
  expect(find.byKey(const ValueKey('connect-action')), findsNothing); // incoming-only
  expect(tester.takeException(), isNull); // 480x680, textScaler 2.0, long labels
  // In normal mode, service offline still permits history/settings navigation.
  expect(find.byKey(const ValueKey('history-page')), findsOneWidget);
  ```
  Add a deep-link test proving a hidden Security/Network section cannot bypass its gate while General/About stay available; preserve identifier/service-gate test coverage.
- [ ] **Step 2: Run red.** `rtk proxy fvm flutter test test/raatik_app_shell_test.dart`; expect missing shell/required behavior failure, not an SDK failure.
- [ ] **Step 3: Implement shell and home.** Native chrome/tab controller remain outside the shell. Use shared navigation, wide sidebar 232 logical pixels, compact bottom navigation; preserve selection while changing size. Compose receive/connect/recent sections as the reference shows, with scroll ownership at the page level and stable keys above. Move existing callbacks and policies with their controls. Separate service-state gating of connection actions from access to local pages. Keep RawAutocomplete and all valid identifier forms.
- [ ] **Step 4: Run green.** Run the new test plus the existing home/responsive/RTL/identifier/service-gate suites listed in `flutter/test/`. Expect no render overflow, lost action or new baseline failure. Record any required native-window check for IN-1.
- [ ] **Step 5: Commit scoped files.** Review diff, stage only this task's files, `rtk git commit -m "feat: compose RaatikDesk native navigation and home"`.

### Task UI-2: Settings layout with preserved behavior

**Files:**
- Modify: `flutter/lib/raatik/settings/settings_shell.dart`, `flutter/lib/desktop/pages/desktop_setting_page.dart`
- Test: `flutter/test/raatik_settings_shell_test.dart`; create `flutter/test/raatik_settings_behavior_test.dart`

**Interfaces:**
- Consumes UI-1 settings slot and existing settings callbacks. Produces no new persistence API.
- Keep current general/security/display/network/plugin/account/printer/about sections and all existing visibility predicates specified in UI-C03. `kRaatikApiEnabled` must not be flipped. UP-4 owns the About update panel later.

- [ ] **Step 1: Add tests around real callback adapters.** Fixture uses a settings store spy; assert a toggled immediate-save option writes once, navigation does not write again, explicit-save options remain explicit, hidden sections stay absent. Assert:
  ```dart
  expect(writes, ['enable-keyboard:true']); // one user action, one existing callback
  expect(find.byKey(const ValueKey('global-save-settings')), findsNothing);
  expect(tester.takeException(), isNull); // compact RTL + long validation text
  ```
  Add tab/shift-tab focus and invalid-value error placement tests using representative network/password controls; do not display real passwords in fixtures.
- [ ] **Step 2: Run red.** `rtk proxy fvm flutter test test/raatik_settings_shell_test.dart test/raatik_settings_behavior_test.dart`; expect proposed layout/semantics failures.
- [ ] **Step 3: Recompose using SettingsShell and existing controls.** Group labels, hints and destructive actions with clear spacing. Match current save semantics rather than the mock Save button. Keep keyboard navigation, disabled reasons, password masking, plugin/printer visibility and narrow-screen section selection.
- [ ] **Step 4: Run green.** Same command plus existing theme/token/RTL tests; compare screenshots at 480x680 and 1366x768 to the reference. Unit screenshots do not substitute for IN-1 native DPI checks.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: refresh RaatikDesk settings presentation"` after staging only listed changes.

### Task UI-3: Actual viewport drives adaptive scale and input

**Files:**
- Create: `flutter/lib/raatik/remote/viewport_geometry.dart`
- Modify: `flutter/lib/desktop/pages/remote_page.dart`, `flutter/lib/models/model.dart` (CanvasModel), `flutter/lib/models/input_model.dart`, `flutter/lib/desktop/widgets/remote_toolbar.dart`
- Test: create `flutter/test/raatik_viewport_geometry_test.dart` and `flutter/test/raatik_remote_viewport_test.dart`

**Interfaces:**
- Produces `RemoteViewportGeometry? fitRemoteViewport(Size viewport, Size remote)` returning immutable `scale:double` and `offset:Offset`; null for nonfinite/nonpositive dimensions.
- Add `CanvasModel.updateViewportSize(Size size)` and stored optional measured size; `getSize()` uses it for the desktop remote image and preserves the old fallback for untouched callers. Call `inputModel.updateImageWidgetSize(size)` and `canvasModel.updateViewportSize(size)` before `canvasModel.updateViewStyle()` on a changed measurement. Clear measurement on view disposal.
- One logical coordinate system: pointer local coordinates originate in the image viewport. Existing scale/origin/scroll transformations stay responsible for converting to remote pixels; do not subtract toolbar height a second time.

- [ ] **Step 1: Add geometry and integration assertions.**
  ```dart
  final g = fitRemoteViewport(const Size(1000, 600), const Size(1920, 1080))!;
  expect(g.scale, closeTo(1000 / 1920, 1e-9));
  expect(g.offset.dx, 0);
  expect(g.offset.dy, closeTo(18.75, 1e-9));
  expect(fitRemoteViewport(Size.zero, const Size(1920, 1080)), isNull);
  ```
  Widget/input-spy tests assert four image corners remain inside measured bounds and clicks just inside them reach the corresponding remote edge (<=1 remote-pixel tolerance). Cover 640x720, toolbar shown/hidden, fullscreen, 100→150→200% DPR changes, negative secondary-monitor origin, original/custom view styles and relative mouse mode. Verify remote resolution/quality callbacks are not invoked by resize.
- [ ] **Step 2: Run red.** `rtk proxy fvm flutter test test/raatik_viewport_geometry_test.dart test/raatik_remote_viewport_test.dart`; expect absent helper/measurement behavior.
- [ ] **Step 3: Implement the measurement path.** Keep toolbar outside the image LayoutBuilder. Update size only when changed, using the existing layout updater without calling setState recursively during layout. Use min(width ratio,height ratio), center adaptive mode, preserve other view styles. Trace every caller of CanvasModel.getSize/updateViewStyle and input transforms before changing shared behavior; leave mobile fallback intact.
- [ ] **Step 4: Run green and record native gap.** Same command plus existing toolbar/responsive tests. Run the two-device DPI/corner/input matrix in IN-1 before calling #800 fixed; test actual decoding and cursor positions, not only the helper.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "fix: fit remote display to measured image viewport"` after reviewing changes to every coordinate caller.

### Task UI-4: Permission dialogs, session tools, chat and file transfer

**Files:**
- Modify: `flutter/lib/desktop/pages/server_page.dart`, `flutter/lib/common/widgets/dialog.dart`, `flutter/lib/common/widgets/chat_page.dart`, `flutter/lib/desktop/pages/file_manager_page.dart`, `flutter/lib/desktop/pages/file_manager_tab_page.dart`, `flutter/lib/desktop/widgets/remote_toolbar.dart`
- Modify/reuse `flutter/lib/raatik/toolbar/remote_toolbar_bar.dart` and `flutter/lib/raatik/dialogs/dialog_style.dart`; use existing theme tokens. Create test helper `flutter/test/raatik_test_app.dart` as specified in UI-C06.
- Test: existing `flutter/test/raatik_toolbar_dialog_test.dart`; create `flutter/test/raatik_auxiliary_surfaces_test.dart`

**Interfaces:**
- Consumes existing permission/accept/reject, chat send, transfer and toolbar action callbacks; no new remote protocol or mock action handler.
- Produces a consistent visual hierarchy and overflow grouping while keeping every existing permitted action reachable.

- [ ] **Step 1: Test representative real handlers through UI adapters.** Assert accept/reject fire once; denied transfer cannot execute via overflow; Enter submits the focused chat action only; Escape dismisses a cancellable dialog without accepting a connection; tab traversal remains in modal scope. Assert `calls == ['reject']`, `transferCalls == 0`, and `tester.takeException() == null` at compact RTL/200% text scale. Include file names/IDs in LTR isolates and long errors that wrap.
- [ ] **Step 2: Run red.** `rtk proxy fvm flutter test test/raatik_toolbar_dialog_test.dart test/raatik_auxiliary_surfaces_test.dart`; expect missing revised layout/semantics assertions.
- [ ] **Step 3: Apply existing design primitives.** Preserve transfer cancellation/progress/error, unread chat state, elevation requests, multi-monitor and permission toggles. Use labelled overflow for narrow toolbar; keep keyboard access and semantic labels. Do not replace production actions with prototype buttons or introduce a new dialog framework.
- [ ] **Step 4: Run green.** Same tests; capture native permission/auth/error/chat/transfer screenshots in IN-1, both languages/themes. Existing terminal/plugin/print screens retain behavior and common theme inheritance.
- [ ] **Step 5: Commit scoped diff.** `rtk git commit -m "feat: align RaatikDesk session tools and dialogs"` after staging only task files.

## Self-review

UI-1 covers home/navigation/service restrictions; UI-2 all settings; UI-3 adaptive geometry and input; UI-4 remaining main surfaces. Review Focus items have test owners. Native fidelity, actual remote pixels and Windows DPI remain explicit IN-1 acceptance gates. This plan does not authorize implementation.
