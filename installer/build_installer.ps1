$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "[1/4] Building Frontend (Vite + TypeScript)..." -ForegroundColor Cyan
if (Get-Command bun -ErrorAction SilentlyContinue) {
    bun run build
} else {
    npm.cmd run build
}
if ($LASTEXITCODE -ne 0) { throw "Frontend Vite build failed (exit code $LASTEXITCODE)." }

Write-Host "[2/4] Building Release Binary (Rust + Tauri)..." -ForegroundColor Cyan
if (-not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = "$Root\src-tauri\target"
}
$targetDir = $env:CARGO_TARGET_DIR
Push-Location "$Root\src-tauri"
cargo build --release --features custom-protocol
$cargoExit = $LASTEXITCODE
Pop-Location
if ($cargoExit -ne 0) { throw "Rust/Tauri release build failed (exit code $cargoExit)." }

Write-Host "[3/4] Updating portable StreamerKit.exe..." -ForegroundColor Cyan
$running = Get-Process -Name "StreamerKit","streamer-kit" -ErrorAction SilentlyContinue
if ($running) {
    foreach ($p in $running) {
        try { [void]$p.CloseMainWindow() } catch {}
    }
    Start-Sleep -Milliseconds 700
    Get-Process -Name "StreamerKit","streamer-kit" -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 300
}
Copy-Item "$targetDir\release\streamer-kit.exe" "$Root\StreamerKit.exe" -Force

$iscc = Get-Command iscc -ErrorAction SilentlyContinue
if (-not $iscc) {
    $candidates = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        "C:\Program Files\Inno Setup 6\ISCC.exe"
    )
    $iscc = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) {
    throw "Inno Setup 6 (ISCC.exe) not found! Install via: winget install -e --id JRSoftware.InnoSetup"
}

Write-Host "[4/4] Compiling Windows Installer..." -ForegroundColor Cyan
$isccArgs = @()
if ($env:STREAMER_KIT_APP_VERSION -and $env:STREAMER_KIT_APP_VERSION.Trim() -ne "") {
    $isccArgs += "/DMyAppVersion=$($env:STREAMER_KIT_APP_VERSION.Trim())"
}
$isccArgs += "$PSScriptRoot\StreamerKit.iss"
& $iscc @isccArgs
if ($LASTEXITCODE -ne 0) { throw "Inno Setup compilation failed (exit code $LASTEXITCODE)." }
Write-Host "Done! Installer created in $PSScriptRoot\output\" -ForegroundColor Green
