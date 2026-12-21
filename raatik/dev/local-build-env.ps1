# Dot-source this file:  . raatik\dev\local-build-env.ps1
# Sets the environment of the CURRENT shell only (nothing permanent).
# Everything lives on drive D: because C: is nearly full.
$env:VCPKG_ROOT                  = 'D:\DevCache\vcpkg'
$env:VCPKG_DEFAULT_BINARY_CACHE  = 'D:\DevCache\vcpkg-archives'
$env:X_VCPKG_REGISTRIES_CACHE    = 'D:\DevCache\vcpkg-registries'
$env:VCPKG_DEFAULT_HOST_TRIPLET  = 'x64-windows-static'
$env:VCPKG_DISABLE_METRICS       = '1'
$env:LIBCLANG_PATH               = 'D:\Toolchains\LLVM-15.0.6\bin'
$env:TEMP                        = 'D:\DevCache\tmp'
$env:TMP                         = 'D:\DevCache\tmp'
foreach ($d in 'D:\DevCache\tmp','D:\DevCache\vcpkg-archives','D:\DevCache\vcpkg-registries') {
    if (-not (Test-Path $d)) { New-Item -ItemType Directory -Force $d | Out-Null }
}
# bindgen (libclang 15) does not find the headers of newer Visual Studio releases by itself
# ("'stdlib.h' file not found"), so take INCLUDE, and only INCLUDE, from vcvars64.bat.
# (The whole developer shell is not imported: it replaces VCPKG_ROOT with the VS copy of vcpkg.)
$raatikVs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * `
    -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $raatikVs) { throw 'MSVC C++ tools not found (vswhere)' }
$raatikInclude = cmd /c "`"$raatikVs\VC\Auxiliary\Build\vcvars64.bat`" >nul 2>&1 && set INCLUDE" |
    Where-Object { $_ -like 'INCLUDE=*' } | Select-Object -First 1
if (-not $raatikInclude) { throw 'vcvars64.bat did not set INCLUDE' }
$env:INCLUDE = $raatikInclude.Substring('INCLUDE='.Length)
Remove-Variable raatikVs, raatikInclude
$raatikPrepend = @('D:\Toolchains\Flutter\3.22.3\bin', 'D:\Toolchains\LLVM-15.0.6\bin')
$env:PATH = (($raatikPrepend + ($env:PATH -split ';' | Where-Object { $raatikPrepend -notcontains $_ })) -join ';')
Remove-Variable raatikPrepend
