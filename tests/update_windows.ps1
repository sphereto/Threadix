# WINDOWS-ONLY, part of a release: installs the last published release, hands it the new installer as
# if it had downloaded it, starts it, and waits until the new version is installed and running.
# This runs the old release's own code, so the files must be as src-tauri/src/update.rs writes them.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = "Stop"

function Fail($message) {
  Write-Host "::error title=Update::$message"
  exit 1
}
$uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Threadix"
function Installed { (Get-ItemProperty $uninstall -ErrorAction SilentlyContinue).DisplayVersion }

$last = gh release list --exclude-drafts --exclude-pre-releases --limit 1 --json tagName --jq ".[0].tagName // empty"
if ($LASTEXITCODE -ne 0) { Fail "could not list the releases" }
if (-not $last) {
  Write-Host "::warning title=Update::NOT CHECKED: there is no earlier release to update from"
  exit 0
}
gh release download $last --pattern "*-setup.exe" --dir old
if ($LASTEXITCODE -ne 0) { Fail "could not download $last" }
Start-Process (Get-ChildItem old/*-setup.exe | Select-Object -First 1).FullName -ArgumentList "/S" -Wait
$old = Installed
if ("v$old" -ne $last) { Fail "installed $last, but Windows lists $old" }
$folder = (Get-ItemProperty $uninstall).InstallLocation.Trim('"')
$exe = Join-Path $folder "threadix.exe"

$new = Get-Content release/latest.json -Raw | ConvertFrom-Json
$updates = Join-Path $env:APPDATA "app.threadix.browser\updates"
New-Item -ItemType Directory $updates -Force | Out-Null
Copy-Item (Join-Path release $new.file) (Join-Path $updates "setup.exe")
$note = @{ version = $new.version; signature = $new.signature; tried = $false } | ConvertTo-Json
[IO.File]::WriteAllText((Join-Path $updates "update.json"), $note) # no byte order mark

Start-Process $exe
$until = (Get-Date).AddMinutes(3)
while ((Get-Date) -lt $until) {
  Start-Sleep 2
  # the new version clears the folder when it starts, so its absence means it is running
  if ((Installed) -eq $Version -and -not (Test-Path $updates) -and (Get-Process threadix -ErrorAction SilentlyContinue)) {
    Start-Sleep 5
    if (-not (Get-Process threadix -ErrorAction SilentlyContinue)) { Fail "$Version started, then closed" }
    Write-Host "PASS $last updated itself to $Version and started again"
    Stop-Process -Name threadix -Force
    exit 0
  }
}
Get-ChildItem $updates -ErrorAction SilentlyContinue | Out-Host
Get-Process threadix, setup, explorer -ErrorAction SilentlyContinue | Format-Table Id, ProcessName, StartTime, Path | Out-Host
$running = [bool](Get-Process threadix -ErrorAction SilentlyContinue)
$note = Test-Path (Join-Path $updates "update.json")
Fail "$last did not become $Version. Windows lists $(Installed), Threadix running: $running, note still there: $note"
