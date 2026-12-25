$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Root

Write-Host "==> typofixer release build" -ForegroundColor Cyan

$Icon = Join-Path $Root "assets\icon.ico"
if (Test-Path $Icon) {
    Write-Host "Embedding icon: $Icon"
}

Write-Host "==> Running tests..." -ForegroundColor Cyan
cargo test
if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

Write-Host "==> Building release exe..." -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$DistDir = Join-Path $Root "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$DistExe = Join-Path $DistDir "typofixer.exe"

$running = Get-Process -Name "typofixer" -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $DistExe }
if ($running) {
    Write-Host "==> Stopping running dist\typofixer.exe..." -ForegroundColor Yellow
    $running | Stop-Process -Force
    Start-Sleep -Milliseconds 300
}

Copy-Item (Join-Path $Root "target\release\typofixer.exe") $DistExe -Force

$Cert = Get-ChildItem "Cert:\CurrentUser\My" -CodeSigningCert | Select-Object -First 1
if (-not $Cert) {
    Write-Host "==> Creating local Code Signing certificate (CN=typofixer)..." -ForegroundColor Cyan
    $Cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=typofixer" -CertStoreLocation "Cert:\CurrentUser\My"
}

Write-Host "==> Signing dist\typofixer.exe..." -ForegroundColor Cyan
$Sig = Set-AuthenticodeSignature -FilePath $DistExe -Certificate $Cert -HashAlgorithm SHA256
Write-Host "Signature status: $($Sig.Status) ($($Cert.Subject))"

$Info = Get-Item $DistExe
$SizeMB = [math]::Round($Info.Length / 1MB, 2)
Write-Host ""
Write-Host "DONE! Ready at: $DistExe ($SizeMB MB)" -ForegroundColor Green
