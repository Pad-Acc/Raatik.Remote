# Runs a test command and fails if it changed the developer's real RaatikDesk settings.
# Tests of this fork once overwrote them.
#
#   pwsh raatik\dev\guard-config.ps1 cargo +1.75.0 test --features flutter --lib <filter>
#
# It never writes, restores or deletes anything in the real folder, and never prints the content
# of a file (they hold keys and passwords). Exit code: the command's, or 90 when the folder
# changed, or 91 when the folder could not be read and copied.
# No param() block on purpose: every argument belongs to the command, including -x and --x.
$ErrorActionPreference = 'Stop'
if ($args.Count -eq 0) { throw 'usage: guard-config.ps1 <command> [arguments...]' }
$command = $args[0]
$rest = @($args | Select-Object -Skip 1)

$real = Join-Path $env:APPDATA 'RaatikDesk\config'
$tmp = 'D:\DevCache\tmp'

function Get-State([string]$folder) {
    $state = [ordered]@{}
    if (Test-Path -LiteralPath $folder) {
        $root = (Get-Item -LiteralPath $folder -Force).FullName
        Get-ChildItem -LiteralPath $root -Recurse -Force | Sort-Object FullName | ForEach-Object {
            $name = $_.FullName.Substring($root.Length + 1)
            $state[$name] = if ($_.PSIsContainer) {
                'folder'
            } else {
                "$($_.Length) $((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash)"
            }
        }
    }
    $state
}

$snapshot = Join-Path $tmp ("raatik-config-snapshot-{0:yyyyMMdd-HHmmss}-{1}" -f (Get-Date), $PID)
try {
    New-Item -ItemType Directory -Force $snapshot | Out-Null
    # The copy holds the same secrets: this user, SYSTEM and administrators only.
    $me = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    icacls $snapshot /inheritance:r /grant "*${me}:(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'cannot restrict the snapshot folder' }
    $before = Get-State $real
    if (Test-Path -LiteralPath $real) {
        Get-ChildItem -LiteralPath $real -Force | Copy-Item -Destination $snapshot -Recurse -Force
    }
} catch {
    Write-Host "guard-config: cannot take a snapshot of $real, the command was NOT run: $_" -ForegroundColor Red
    exit 91
}

$code = 1
try {
    $global:LASTEXITCODE = 0
    & $command @rest
    $code = $LASTEXITCODE
} finally {
    $after = Get-State $real
    $changes = @(
        foreach ($name in $before.Keys) {
            if (-not $after.Contains($name)) { "removed: $name" }
            elseif ($after[$name] -ne $before[$name]) { "changed: $name" }
        }
        foreach ($name in $after.Keys) { if (-not $before.Contains($name)) { "added:   $name" } }
    )
    if ($changes.Count -gt 0) {
        Write-Host ''
        Write-Host "!!! THE REAL RAATIKDESK SETTINGS CHANGED: $real" -ForegroundColor Red
        $changes | ForEach-Object { Write-Host "!!!   $_" -ForegroundColor Red }
        Write-Host "!!! Nothing was restored. The state from before the run is in: $snapshot" -ForegroundColor Red
        Write-Host '!!! Close RaatikDesk, compare, and copy back by hand. A running RaatikDesk also writes there.' -ForegroundColor Red
        exit 90
    }
    # Unchanged: the copy of the secrets is not needed any more. It is this run's own folder.
    Remove-Item -LiteralPath $snapshot -Recurse -Force
    Write-Host "guard-config: $real is unchanged ($($before.Count) entries)."
}
exit $code
