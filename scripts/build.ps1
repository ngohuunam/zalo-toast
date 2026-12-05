param([switch]$Test, [switch]$SkipDeploy)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent

# Find cargo: PATH first, then the per-user rustup install.
$cargo = $null
$cargoCommand = Get-Command cargo -ErrorAction SilentlyContinue
if ($cargoCommand) {
    $cargo = $cargoCommand.Source
} elseif ($env:USERPROFILE -and (Test-Path (Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'))) {
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
} else {
    throw 'cargo not found. Install Rust (rustup) or add cargo to PATH.'
}

Push-Location $project
try {
    if ($Test) {
        & $cargo test --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo tests failed' }
    }
    & $cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item (Join-Path $project 'target\release\zrust-notify-cpui.exe') (Join-Path $project 'dist\Zrust.NotifyCpui.exe') -Force
    # Windows only grants Medium integrity to processes started from a trusted
    # volume on this machine; this repository lives on D:, where every child runs
    # Low and cannot add a tray icon. (This variant registers no toast activator;
    # the tray is the remaining Medium-only surface.)
    # Deploy the runnable copy to the profile drive so the tray works.
    if (-not $SkipDeploy -and $env:LOCALAPPDATA) {
        $deploy = Join-Path $env:LOCALAPPDATA 'ZrustNotifyCpui'
        New-Item -ItemType Directory -Force $deploy | Out-Null
        $target = Join-Path $deploy 'Zrust.NotifyCpui.exe'
        $running = Get-Process -Name 'Zrust.NotifyCpui' -ErrorAction SilentlyContinue
        if ($running) { throw 'Close the running Zrust Notify CPUI before deploying a new copy.' }
        Copy-Item (Join-Path $project 'dist\Zrust.NotifyCpui.exe') $target -Force
        Write-Output "Deployed: $target"
    }
    Get-Item dist\Zrust.NotifyCpui.exe | Select-Object FullName, Length
} finally { Pop-Location }
