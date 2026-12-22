# raatik/dev: local Rust compile and test loop (Windows, everything on drive D:)

Purpose: compile, link and run `cargo test --features flutter --lib <filter>` on a workstation
whose C: drive is nearly full. It does **not** build the Flutter Windows app or the installer
(GitHub Actions `raatik-windows` does that), and the app cannot be started here.

## Scripts

- `local-build-env.ps1` - dot-source it in every shell (`. raatik\dev\local-build-env.ps1`).
  Sets, for the current shell only: `VCPKG_ROOT=D:\DevCache\vcpkg`,
  `VCPKG_DEFAULT_BINARY_CACHE=D:\DevCache\vcpkg-archives`,
  `X_VCPKG_REGISTRIES_CACHE=D:\DevCache\vcpkg-registries`, `VCPKG_DEFAULT_HOST_TRIPLET=x64-windows-static`,
  `LIBCLANG_PATH=D:\Toolchains\LLVM-15.0.6\bin`, `TEMP`/`TMP=D:\DevCache\tmp`, and puts
  `D:\Toolchains\Flutter\3.22.3\bin` and the LLVM `bin` first on `PATH`. Nothing permanent.
  It also sets `INCLUDE` from the newest `vcvars64.bat` (found with `vswhere`): without it bindgen (libclang 15)
  does not find the headers of Visual Studio 18 (`'stdlib.h' file not found` in `kcp-sys` and `scrap`).
- `guard-config.ps1 <command> [arguments...]` - runs a test command and fails loudly (exit 90) if
  anything in `%APPDATA%\RaatikDesk\config` changed (names, sizes, hashes). It then keeps the copy taken
  before the run in `D:\DevCache\tmp\raatik-config-snapshot-*` for restoring by hand; it never touches
  the real folder and prints no file content. After an unchanged run the copy is deleted.
- `generate-bridge.ps1 [-RepoRoot <root>]` - same steps as the `generate-bridge` job of
  `raatik-windows.yml` (flutter pub get with `extended_text` 13, then
  `flutter_rust_bridge_codegen` with `--llvm-path D:\Toolchains\LLVM-15.0.6`). Run it after any change to
  `src/flutter_ffi.rs`. It restores `flutter/pubspec.yaml` (and `pubspec.lock`) byte for byte afterwards;
  the generated files are git-ignored and are never committed. Defaults to the repo it lives in.

## Warning: your own RaatikDesk settings

Tests of this fork have overwritten the real settings in `%APPDATA%\RaatikDesk\config` of a developer.
On a workstation that has RaatikDesk settings, **do not run the `hbb_common` tests and do not run the
whole root test suite**; `raatik-check` on GitHub runs both. Run only filtered tests, through the guard:

```powershell
. raatik\dev\local-build-env.ps1
pwsh raatik\dev\guard-config.ps1 cargo +1.75.0 test --features flutter --lib <filter>
```

Known: the `lang::` filter still writes to the real `RaatikDesk_local.toml`
(`test_powered_by_is_branded` sets the `lang` option), so the guard reports it. In the run that showed
this, only the order of the lines had changed.

## Use

```powershell
. raatik\dev\local-build-env.ps1
pwsh raatik\dev\generate-bridge.ps1            # only if src/bridge_generated.rs is missing/stale
cargo +1.75.0 check --features flutter --lib
pwsh raatik\dev\guard-config.ps1 cargo +1.75.0 test --features flutter --lib <filter>
```

First build per dependency set is slow (native libraries come from the vcpkg install below);
later rounds reuse `target\`. The loop was proven on a plain-file export of upstream 1.5.5 with
`CARGO_TARGET_DIR=<repo>\target`, so its compiled dependencies are there already.
Needs the MSVC C++ build tools, a Windows SDK and the Rust toolchain `1.75.0-x86_64-pc-windows-msvc`.

## Native libraries (one-time, manifest = repo `vcpkg.json`)

```powershell
. raatik\dev\local-build-env.ps1
vcpkg install --triplet x64-windows-static --x-install-root="$env:VCPKG_ROOT\installed" --clean-after-build
```
The vcpkg clone must be a FULL clone (a `--filter=blob:none` clone makes vcpkg's parallel git calls
fail with "getaddrinfo() thread failed to start"). vcpkg commit `9e593bb18ea69cc5095e012465dcd675a822ed0d`.

## Folders outside the repo (all on D:)

| Folder | What |
|---|---|
| `D:\Toolchains\LLVM-15.0.6` | LLVM 15.0.6 extracted with 7-Zip (the installer is never run: it asks for UAC) |
| `D:\DevCache\vcpkg` | vcpkg clone, `downloads`, `buildtrees`, `installed` |
| `D:\DevCache\vcpkg-archives`, `D:\DevCache\vcpkg-registries` | vcpkg binary and registry caches |
| `D:\DevCache\tmp` | `TEMP`/`TMP`; also the downloaded `LLVM-15.0.6-win64.exe` |
| `D:\DevCache\rd-1.5.5-pristine` | plain-file export of upstream 1.5.5 (not a worktree); delete after Task 5 |
| `D:\DevCache\cargo\bin` | `cargo-expand` 1.0.95, `flutter_rust_bridge_codegen` 1.80.1 (via the `~\.cargo` junction) |

## Remove everything again

```powershell
Remove-Item -Recurse -Force D:\Toolchains\LLVM-15.0.6, D:\DevCache\vcpkg, D:\DevCache\vcpkg-archives, `
  D:\DevCache\vcpkg-registries, D:\DevCache\rd-1.5.5-pristine
Remove-Item -Force D:\DevCache\cargo\bin\cargo-expand.exe, D:\DevCache\cargo\bin\flutter_rust_bridge_codegen.exe
Remove-Item -Force D:\DevCache\tmp\LLVM-15.0.6-win64.exe
# D:\DevCache\tmp may hold other tools' files; empty it only if nothing else uses it.
# The compiled dependencies are in <repo>\target (git-ignored): `cargo clean` or delete it.
```
