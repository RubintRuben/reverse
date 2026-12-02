# Downloads a pinned FFmpeg build (gyan.dev "essentials", GPL) and places it
# where Tauri expects the sidecar binary. Used by CI and for local builds.
param([string]$Version = "9.1")
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe"
$marker = "$dest.version"
if ((Test-Path $dest) -and (Test-Path $marker) -and ((Get-Content $marker) -eq $Version)) {
  Write-Host "ffmpeg $Version already present"; exit 0
}
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("ffmpeg-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Force $tmp | Out-Null
$zip = Join-Path $tmp "ffmpeg.zip"
$url = "https://github.com/GyanD/codexffmpeg/releases/download/$Version/ffmpeg-$Version-essentials_build.zip"
Write-Host "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
Expand-Archive -Path $zip -DestinationPath $tmp -Force
$exe = Get-ChildItem -Path $tmp -Recurse -Filter ffmpeg.exe | Select-Object -First 1
New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
Copy-Item $exe.FullName $dest -Force
Set-Content -Path $marker -Value $Version
Remove-Item -Recurse -Force $tmp
Write-Host "ffmpeg $Version -> $dest"
