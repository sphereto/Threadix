# Builds the portable zip from an already-built release exe.
# Usage: pwsh scripts/package-portable.ps1 -Version 0.1.0 [-Suffix -abc1234]
param(
  [Parameter(Mandatory)][string]$Version,
  # Appended to the name, e.g. "-abc1234" for test builds.
  [string]$Suffix = "",
  [string]$Exe = "target/release/threadix.exe"
)
$ErrorActionPreference = "Stop"

if (-not (Test-Path $exe)) { throw "Build first: $exe not found" }

$name = "Threadix-$Version$Suffix-portable-win-x64"
$stage = "dist-portable/$name"
Remove-Item dist-portable -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $stage | Out-Null

Copy-Item $Exe "$stage/Threadix.exe"
# This file is what switches Threadix into portable mode: all data stays in ThreadixData\ beside the exe.
"Delete this file to store data in your Windows profile instead." | Set-Content "$stage/portable.txt" -Encoding utf8
Copy-Item LICENSE $stage
@"
Threadix (portable)

Run Threadix.exe. Your data is kept in the ThreadixData folder next to it, so you can
move or copy this whole folder (for example to a flash drive).

Needs Windows 10 or 11 with the Microsoft Edge WebView2 Runtime (already present on
up-to-date systems; if Threadix will not start, install it from
https://developer.microsoft.com/microsoft-edge/webview2/).

Only run one copy at a time per folder. Keep the drive connected while Threadix is open.
"@ | Set-Content "$stage/README.txt" -Encoding utf8

New-Item -ItemType Directory -Path release -Force | Out-Null
Compress-Archive -Path $stage -DestinationPath "release/$name.zip" -Force
Write-Host "Created release/$name.zip"
