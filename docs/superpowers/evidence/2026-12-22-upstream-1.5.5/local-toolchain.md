# Local Rust compile and test loop (Task 0)

Result: **the loop works.** Upstream 1.5.5 (plain-file export) compiles, links and passes the filtered
`video_qos` tests on this workstation. The Flutter Windows app and the installer are not built here.

## Versions

| Item | Version / location |
|---|---|
| Rust | 1.75.0 (`82e1608df`, 2023-12-21), `x86_64-pc-windows-msvc` |
| MSVC | Visual Studio 18 BuildTools (18.10.12210.168), tools 14.51.36231, Windows SDK 10.0.26100.0 |
| LLVM / libclang | 15.0.6, `D:\Toolchains\LLVM-15.0.6` (extracted with 7-Zip, installer not run) |
| vcpkg | commit `9e593bb18ea69cc5095e012465dcd675a822ed0d`, full clone, `D:\DevCache\vcpkg` |
| vcpkg libraries | triplet `x64-windows-static`: aom 3.14.1, ffmpeg 7.1.1, libjpeg-turbo 3.2.0, libvpx 1.15.2, libyuv 1857, opus 1.5.2, mfx-dispatch 1.35.1, ffnvcodec 12.1.14.0, amd-amf 1.4.35 |
| cargo-expand | 1.0.95 |
| flutter_rust_bridge_codegen | 1.80.1 |
| Flutter (bridge generation) | 3.22.3, `D:\Toolchains\Flutter\3.22.3` |

## Steps and durations (2026-12-22, local time)

Durations come from the logs and file times in `D:\DevCache`. C:/D: free space after each single step
was not recorded; see the start and end values below.

| Step | What happened | Duration |
|---|---|---|
| 1 start | started 00:47:01 | not recorded |
| 2 env script | written | not recorded |
| 3 vcpkg clone and bootstrap | the first partial clone made `vcpkg install` fail; changed to a full clone | not recorded |
| 4 pristine export | `D:\DevCache\rd-1.5.5-pristine` | not recorded |
| 5 `vcpkg install` | attempt 1 (00:50:14) and attempt 2 (00:54:50) failed at the port version fetch (`getaddrinfo() thread failed to start`); attempt 3 (00:58:00) after the full clone succeeded | 27 min (attempt 3, vcpkg's own figure); ffmpeg 8.9 min, aom 5.5 min, libvpx 4.2 min, libyuv 3.2 min |
| 6 LLVM | download 00:47:05 to 00:48:53, extracted by 00:50:28 | download about 1 min 50 s |
| 7 bridge tools | `cargo-expand.exe` 00:52:13, codegen 00:54:28 | not recorded |
| 8 bridge generation in the export | outputs written 01:00:00 to 01:07:02 | about 7 min between first and last output |
| 9 attempt 1 | failed, see below | 1.9 min |
| 9 attempt 2 | passed (finished 01:31:43) | 2.8 min (cargo: 2m 43s, after attempt 1 had built part of the dependencies) |

## Step 9

Command, in `D:\DevCache\rd-1.5.5-pristine`, after dot-sourcing `raatik/dev/local-build-env.ps1`, with
`CARGO_TARGET_DIR=D:\Projects\RAATIK\RaatikRemote\rustdesk\target`:

    cargo +1.75.0 test --features flutter --lib video_qos

Attempt 1 (exit 101): bindgen found no system headers (`kcp-sys`: `'stdlib.h' file not found`;
`scrap`: `'inttypes.h' file not found`). libclang 15 does not find Visual Studio 18 by itself.
Fix (the first one tried): `local-build-env.ps1` now takes `INCLUDE` from `vcvars64.bat`.

Attempt 2 (exit 0):

    Finished test [unoptimized + debuginfo] target(s) in 2m 43s
    running 23 tests
    test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 262 filtered out; finished in 1.21s

Log: `D:\DevCache\tmp\step9.log` (attempt 2 overwrote attempt 1). The full test suite was not run.
`generate-bridge.ps1` was not rerun after the `INCLUDE` change.

## Free space

| | C: | D: |
|---|---|---|
| Start (00:47) | 12.24 GB | 499.63 GB |
| End (01:31) | 13.75 GB | 481.91 GB |

C: was not measured after every step. D: use includes work of other tasks running at the same time.

## Kept

`D:\DevCache\rd-1.5.5-pristine` stays until after Task 5, to tell a broken toolchain from a broken merge.
How to remove everything: `raatik/dev/README.md`.
