# Bumps the version everywhere, commits, tags and pushes.
# GitHub Actions then builds the installer + signed update and publishes a release.
# Usage:  ./scripts/release.ps1 0.2.0
param([Parameter(Mandatory = $true)][string]$Version)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version must look like 1.2.3" }

$pkg = [IO.File]::ReadAllText("$root/package.json")
$pkg = $pkg -replace '"version":\s*"[^"]+"', "`"version`": `"$Version`""
[IO.File]::WriteAllText("$root/package.json", $pkg)

$conf = [IO.File]::ReadAllText("$root/src-tauri/tauri.conf.json")
$conf = $conf -replace '"version":\s*"[^"]+"', "`"version`": `"$Version`""
[IO.File]::WriteAllText("$root/src-tauri/tauri.conf.json", $conf)

$cargo = [IO.File]::ReadAllText("$root/src-tauri/Cargo.toml")
# Only the [package] version (the first match), not dependency versions.
$cargo = ([regex]'(?m)^version = "[^"]+"').Replace($cargo, "version = `"$Version`"", 1)
[IO.File]::WriteAllText("$root/src-tauri/Cargo.toml", $cargo)

# Native tools write progress to stderr; don't let PowerShell treat that as an error.
$ErrorActionPreference = "Continue"
function Invoke-Step([string]$cmd) {
  cmd /c "$cmd 2>&1"
  if ($LASTEXITCODE -ne 0) { throw "Failed: $cmd" }
}
Push-Location src-tauri; cmd /c "cargo update -p reverse --offline >nul 2>&1"; Pop-Location
Invoke-Step "git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock scripts/release.ps1"
Invoke-Step "git commit -m ""Release v$Version"""
Invoke-Step "git tag v$Version"
Invoke-Step "git push origin HEAD"
Invoke-Step "git push origin v$Version"
Write-Host "Pushed v$Version - GitHub Actions is building the release now."
