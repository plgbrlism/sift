param(
    [string]$Prefix = (Join-Path $env:LOCALAPPDATA "Programs\sift"),
    [string]$Features = ""
)
$ErrorActionPreference = "Stop"

Set-Location $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "cargo not found; install Rust from https://rustup.rs"
    exit 1
}

$buildArgs = @("build", "--release")
if ($Features) {
    $buildArgs += @("--features", $Features)
}
& cargo @buildArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$binDir = Join-Path $Prefix "bin"
New-Item -ItemType Directory -Force -Path $binDir | Out-Null
$src = Join-Path $PSScriptRoot "target\release\sift.exe"
$dst = Join-Path $binDir "sift.exe"
Copy-Item $src $dst -Force

Write-Host "installed sift to $dst"

$completion = Join-Path $PSScriptRoot "docs\generated\completions\sift.ps1"
if (Test-Path $completion) {
    $shareDir = Join-Path $Prefix "share\powershell"
    New-Item -ItemType Directory -Force -Path $shareDir | Out-Null
    Copy-Item $completion (Join-Path $shareDir "sift.ps1") -Force
    Write-Host "installed PowerShell completion to $(Join-Path $shareDir 'sift.ps1')"
    Write-Host "  add to your profile: . '$(Join-Path $shareDir 'sift.ps1')'"
}

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath -notlike "*$binDir*") {
    Write-Host "note: add $binDir to your user PATH, then open a new terminal:"
    Write-Host "  setx PATH \"$userPath;$binDir\""
}
foreach ($tool in @("ffmpeg", "ffprobe")) {
    if (Get-Command $tool -ErrorAction SilentlyContinue) {
        Write-Host "dependency ok: $tool"
    } else {
        Write-Warning "$tool not found; video features need it (winget install Gyan.FFmpeg)"
    }
}
if (Get-Command ffmpeg -ErrorAction SilentlyContinue) {
    Write-Host "note: libheif is optional for HEIC/HEIF/AVIF (install a compatible DLL if needed)"
}
Write-Host "run 'sift doctor' after setup to verify tools, models and drives"
