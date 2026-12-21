# Generates the flutter_rust_bridge files (src/bridge_generated.rs, src/bridge_generated.io.rs,
# flutter/lib/generated_bridge.dart, flutter/lib/generated_bridge.freezed.dart,
# flutter/macos/Runner/bridge_generated.h, flutter/ios/Runner/bridge_generated.h).
# Same steps as the "generate-bridge" job of .github/workflows/raatik-windows.yml, but local:
#   pwsh raatik\dev\generate-bridge.ps1 [-RepoRoot <repo root>]
# The generated files are git-ignored and must never be committed.
# flutter/pubspec.yaml is edited for `flutter pub get` (extended_text 14 -> 13, as in CI) and
# restored afterwards so `git status` shows no change.
param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'local-build-env.ps1')
# codegen shells out to plain rustfmt/cargo; use the pinned 1.75 toolchain like CI (needs the rustfmt component).
$env:RUSTUP_TOOLCHAIN = '1.75.0'

$pubspec = Join-Path $RepoRoot 'flutter\pubspec.yaml'
$lock    = Join-Path $RepoRoot 'flutter\pubspec.lock'
$origPub = [System.IO.File]::ReadAllBytes($pubspec)
$origLock = if (Test-Path $lock) { [System.IO.File]::ReadAllBytes($lock) } else { $null }
$hadLock = Test-Path $lock

function Invoke-Checked([string]$what, [scriptblock]$block) {
    & $block
    if ($LASTEXITCODE -ne 0) { throw "$what failed with exit code $LASTEXITCODE" }
}

try {
    Push-Location $RepoRoot
    # extended_text 14 needs a newer Dart than Flutter 3.22.3 ships; downgrade for resolution.
    $text = [System.Text.Encoding]::UTF8.GetString($origPub)
    $text = $text.Replace('extended_text: 14.0.0', 'extended_text: 13.0.0')
    [System.IO.File]::WriteAllBytes($pubspec, [System.Text.Encoding]::UTF8.GetBytes($text))

    Push-Location (Join-Path $RepoRoot 'flutter')
    try { Invoke-Checked 'flutter pub get' { flutter pub get } } finally { Pop-Location }

    $codegen = Join-Path $env:USERPROFILE '.cargo\bin\flutter_rust_bridge_codegen.exe'
    Invoke-Checked 'flutter_rust_bridge_codegen' {
        & $codegen --rust-input ./src/flutter_ffi.rs --dart-output ./flutter/lib/generated_bridge.dart --c-output ./flutter/macos/Runner/bridge_generated.h --llvm-path D:\Toolchains\LLVM-15.0.6
    }
    Copy-Item -Force ./flutter/macos/Runner/bridge_generated.h ./flutter/ios/Runner/bridge_generated.h
}
finally {
    Pop-Location -ErrorAction SilentlyContinue
    [System.IO.File]::WriteAllBytes($pubspec, $origPub)
    if ($hadLock) { [System.IO.File]::WriteAllBytes($lock, $origLock) }
    elseif (Test-Path $lock) { Remove-Item -Force $lock }
}
foreach ($f in 'src\bridge_generated.rs','flutter\lib\generated_bridge.dart') {
    if (-not (Test-Path (Join-Path $RepoRoot $f))) { throw "missing $f after generation" }
}
Write-Host 'bridge files generated; flutter/pubspec.yaml restored.'
