# WINDOWS-ONLY: installs the built setup file silently, checks that Windows would offer Threadix
# as a default browser, then uninstalls and checks the entries are gone. Run after a build.
$ErrorActionPreference = "Stop"

function Fail($message) {
  Write-Host "::error title=Installer::$message"
  exit 1
}
function Value($key, $name) {
  (Get-ItemProperty -Path $key -Name $name -ErrorAction SilentlyContinue).$name
}

$setup = Get-ChildItem target/ci/bundle/nsis/*-setup.exe | Select-Object -First 1
if (-not $setup) { Fail "no setup file was built" }
Start-Process $setup.FullName -ArgumentList "/S" -Wait

$capabilities = Value "HKCU:\Software\RegisteredApplications" "Threadix"
if (-not $capabilities) { Fail "not listed in RegisteredApplications" }
foreach ($scheme in "http", "https") {
  if ((Value "HKCU:\$capabilities\URLAssociations" $scheme) -ne "ThreadixURL") { Fail "no $scheme association" }
}
$command = Value "HKCU:\Software\Classes\ThreadixURL\shell\open\command" "(default)"
if ($command -notmatch '^"([^"]+)" "%1"$') { Fail "unexpected open command: $command" }
$exe = $Matches[1]
if (-not (Test-Path $exe)) { Fail "the open command points at a missing file: $exe" }
$folder = Split-Path $exe
if (Test-Path (Join-Path $folder "portable.txt")) { Fail "the installed copy would run as portable" }
Write-Host "PASS installed and registered as a browser: $exe"

# "_?=" makes the uninstaller finish before returning
Start-Process (Join-Path $folder "uninstall.exe") -ArgumentList "/S", "_?=$folder" -Wait
if (Value "HKCU:\Software\RegisteredApplications" "Threadix") { Fail "still listed after uninstalling" }
if (Test-Path "HKCU:\Software\Classes\ThreadixURL") { Fail "the link class is left after uninstalling" }
Write-Host "PASS uninstalled cleanly"
