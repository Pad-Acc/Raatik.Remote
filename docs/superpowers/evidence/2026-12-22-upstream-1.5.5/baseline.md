# Pre-merge test baseline (RaatikDesk 1.5.5 upstream merge)

Branch: `raatik/2026.12-upstream-1.5.5` in R, at `cf0537d8c` before this file.
Environment: Windows workstation, `TEMP=TMP=D:\DevCache\tmp`.

## 1. H tests (`hbb_common`)

- Command: `cargo +1.75.0 test -p hbb_common --lib` (from R)
- Exit code: 0
- Result: 93 passed, 0 failed, 1 ignored
- Failing tests: none

## 2. Flutter widget tests (`raatik_*`, Flutter 3.22.3)

- Command: `D:\Toolchains\Flutter\3.22.3\bin\flutter test --no-pub` with every `test/raatik_*` file in one invocation (from `R\flutter`)
- Exit code: 1
- Result (Flutter summary `+440 -2`): 440 passed, 2 failed
- Failing entries:
  1. `test/raatik_settings_icon_test.dart`: "desktop_tab_page Settings ActionIcon uses Icons.settings not IconFont.menu" (Expected: true, Actual: false). This is the known baseline failure.
  2. `test/raatik_test_app.dart`: "Failed to load ... Compilation failed" (`Undefined name 'main'`). This is not a real failure of the app. `raatik_test_app.dart` is a shared helper with no `main()`, and it was passed in the file list by mistake. It is not a test file. Not rerun, per the one-run rule; a later run should leave it out of the file list.

## 3. Python gate tests

- Command: `python raatik/test_verify_manifest_uac.py`
  - Exit code: 0
  - Result: 10 ran, 10 passed (OK)
  - Failing tests: none
- Command: `python raatik/test_verify_windows_icons.py`
  - Exit code: 0
  - Result: 6 ran, 6 passed (OK)
  - Failing tests: none

## Summary

Everything passes except the known `raatik_settings_icon_test.dart` failure and the helper-file load error (`raatik_test_app.dart`). H tests and both Python gates are green. No failures were fixed.
