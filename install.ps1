param(
    [string]$Prefix = (Join-Path $env:LOCALAPPDATA "Programs\sift")
)
$ErrorActionPreference = "Stop"

Set-Location $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "cargo not found; install Rust from https://rustup.rs"
    exit 1
}

cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$binDir = Join-Path $Prefix "bin"
New-Item -ItemType Directory -Force -Path $binDir | Out-Null
$src = Join-Path $PSScriptRoot "target\release\sift.exe"
$dst = Join-Path $binDir "sift.exe"
Copy-Item $src $dst -Force

Write-Host "installed sift to $dst"
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath -notlike "*$binDir*") {
    Write-Host "note: add $binDir to your user PATH, then open a new terminal:"
    Write-Host "  setx PATH \"$userPath;$binDir\""
}
