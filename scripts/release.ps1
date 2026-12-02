# Bumps the version everywhere, commits, tags and pushes.
# GitHub Actions then builds the installer + signed update and publishes a release.
# Usage:  ./scripts/release.ps1 0.2.0
param([Parameter(Mandatory = $true)][string]$Version)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version must look like 1.2.3" }

$pkg = Get-Content package.json -Raw
$pkg = $pkg -replace '"version":\s*"[^"]+"', "`"version`": `"$Version`""
[IO.File]::WriteAllText("$root/package.json", $pkg)

$conf = Get-Content src-tauri/tauri.conf.json -Raw
$conf = $conf -replace '"version":\s*"[^"]+"', "`"version`": `"$Version`""
[IO.File]::WriteAllText("$root/src-tauri/tauri.conf.json", $conf)

$cargo = Get-Content src-tauri/Cargo.toml -Raw
$cargo = [regex]::Replace($cargo, '(?m)^version = "[^"]+"', "version = `"$Version`"", 1)
[IO.File]::WriteAllText("$root/src-tauri/Cargo.toml", $cargo)

Push-Location src-tauri; cargo update -p reverse --offline 2>$null; Pop-Location
git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "Release v$Version"
git tag "v$Version"
git push origin HEAD
git push origin "v$Version"
Write-Host "Pushed v$Version - GitHub Actions is building the release now."
