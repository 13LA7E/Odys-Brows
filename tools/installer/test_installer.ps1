# Tests installer.nsi with a tiny stand-in for the browser (about a minute, needs NSIS).
#   powershell -ExecutionPolicy Bypass -File tools\installer\test_installer.ps1
# Everything it makes is called "ConstellationsInstallerTest" (folder, shortcuts, registry), so a real
# install, its profile and its shortcuts are not touched.
param([string]$Nsi = (Join-Path $PSScriptRoot 'installer.nsi'))
$ErrorActionPreference = 'Stop'
$name = 'ConstellationsInstallerTest'
$makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $makensis = 'C:\Program Files (x86)\NSIS\makensis.exe' }
if (-not (Test-Path $makensis)) { Write-Error 'NSIS is not installed.' }

$work = Join-Path ([IO.Path]::GetTempPath()) "cons-installer-$PID"
$dir = Join-Path $env:LOCALAPPDATA "Programs\$name"
$menu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) "$name.lnk"
$uninst = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
$profileDir = Join-Path $env:LOCALAPPDATA $name
$log = Join-Path $work 'started.log'
$script:failed = 0
function Check($what, $ok, $info = '') {
    if ($ok) { Write-Host "PASS $what" } else { $script:failed++; Write-Host "FAIL $what :: $info" }
}

New-Item -ItemType Directory -Force $work | Out-Null
# The stand-in: notes that it was started; "hold <seconds>" keeps running, which locks its own exe,
# and keeps constellations.dll open the way a loaded program library is.
Add-Type -OutputType WindowsApplication -OutputAssembly "$work\app.exe" -TypeDefinition @"
using System; using System.IO; using System.Threading;
static class App { static void Main(string[] a) {
  string dir = AppDomain.CurrentDomain.BaseDirectory;
  if (a.Length == 2 && a[0] == "hold") {
    using (File.Open(Path.Combine(dir, "constellations.dll"), FileMode.Open, FileAccess.Read, FileShare.Read))
      Thread.Sleep((int)(double.Parse(a[1], System.Globalization.CultureInfo.InvariantCulture) * 1000));
  } else File.AppendAllText(@"$log", File.ReadAllText(Path.Combine(dir, "constellations.dll")) + "\n");
} }
"@

function New-Setup($version) {
    $pay = "$work\payload-$version"
    New-Item -ItemType Directory -Force "$pay\ui\sub", "$pay\locales" | Out-Null
    Copy-Item "$work\app.exe" "$pay\constellations.exe"
    foreach ($f in 'constellations.dll', 'libcef.dll', 'chrome_elf.dll', 'ui\index.html', 'ui\sub\page.js', 'locales\en.pak', "only-$version.txt") {
        [IO.File]::WriteAllText("$pay\$f", $version)
    }
    & $makensis /V2 "/DPRODUCT_NAME=$name" "/DPRODUCT_APP_PATH=$name.exe" "/DPAYLOAD=$pay" "/DOUTPUT=$work\Setup-$version.exe" /DWAIT_SECONDS=4 $Nsi | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "makensis failed for $version" }
    Copy-Item "$work\Setup-$version.exe" "$work\Constellations-Update-$version.exe"
}
# Which version each installed file is from: all one letter, or the install is mixed.
function Get-Versions { (@('constellations.dll', 'libcef.dll', 'chrome_elf.dll', 'ui\index.html', 'ui\sub\page.js', 'locales\en.pak') | ForEach-Object { if (Test-Path "$dir\$_") { [IO.File]::ReadAllText("$dir\$_") } else { '-' } }) -join '' }
function Get-Leftovers { @(Get-ChildItem $dir -Force -Filter '.*' | ForEach-Object Name) -join ',' }
function Get-Started { if (Test-Path $log) { (Get-Content $log) -join '' } else { '' } }
function Start-Holding($seconds) { Start-Process "$dir\constellations.exe" -ArgumentList 'hold', $seconds -PassThru; Start-Sleep -Milliseconds 700 }
function Wait-Started($text) { foreach ($i in 1..30) { if ((Get-Started) -eq $text) { return $true }; Start-Sleep -Milliseconds 100 }; $false }

try {
    New-Setup 'A'; New-Setup 'B'

    # 1. First install.
    $p = Start-Process "$work\Setup-A.exe" '/S' -PassThru -Wait
    Check 'a first install puts every file in place' ($p.ExitCode -eq 0 -and (Get-Versions) -eq 'AAAAAA') "exit $($p.ExitCode) $(Get-Versions)"
    Check 'and registers the program once' ((Get-ItemProperty $uninst).DisplayName -eq $name -and (Test-Path "$dir\uninstall.exe") -and (Test-Path "$menu\$name\$name.lnk"))
    Check 'a silent setup does not start the browser' ((Get-Started) -eq '') (Get-Started)

    # 2. The update as 0.1.9 and older start it (only /S), while the browser is still closing.
    'old' | Set-Content "$dir\uninstall.ps1"; Copy-Item "$menu\$name\$name.lnk" "$menu\$name.lnk"
    $null = Start-Holding 2.5
    $p = Start-Process "$work\Constellations-Update-B.exe" '/S' -PassThru -Wait
    Check 'an update waits for a browser that is slow to close, and replaces every file' ($p.ExitCode -eq 0 -and (Get-Versions) -eq 'BBBBBB') "exit $($p.ExitCode) $(Get-Versions)"
    Check 'and starts the new browser once' (Wait-Started 'B') (Get-Started)
    Check 'and leaves no working folders' ((Get-Leftovers) -eq '') (Get-Leftovers)
    Check 'and clears what 0.1.0 left (its uninstaller, a second Start menu entry)' (-not (Test-Path "$dir\uninstall.ps1") -and -not (Test-Path "$menu\$name.lnk"))
    if (Test-Path $log) { Remove-Item $log }
    Remove-Item "$dir\only-A.txt"  # a file the new version no longer has stays; not what step 3 looks at

    # 3. The browser never closes: nothing may change.
    $h = Start-Holding 60
    $p = Start-Process "$work\Setup-A.exe" '/S' -PassThru -Wait
    Check 'a silent setup gives up when the browser stays open' ($p.ExitCode -eq 2) "exit $($p.ExitCode)"
    Check 'and changes nothing' ((Get-Versions) -eq 'BBBBBB' -and (Get-Leftovers) -eq '' -and -not (Test-Path "$dir\only-A.txt")) "$(Get-Versions) $(Get-Leftovers)"

    # 4. The same as an update: the old browser comes back and a message says why.
    $p = Start-Process "$work\Setup-A.exe" '/S', '/UPDATE' -PassThru
    $closed = $false
    foreach ($i in 1..100) { $p.Refresh(); if ($p.HasExited) { break }; if ($p.MainWindowHandle -ne 0) { $closed = $p.CloseMainWindow() }; Start-Sleep -Milliseconds 150 }
    Check 'an update that has to give up says so in a window' $closed
    Check 'and starts the version that is still there' ((Wait-Started 'B') -and (Get-Versions) -eq 'BBBBBB') "$(Get-Started) $(Get-Versions)"
    if (-not $p.HasExited) { $p.Kill() }
    Stop-Process -Id $h.Id -Force; $h.WaitForExit()

    # 5. A file that can't be moved in the middle of the swap: the old version is put back.
    $f = [IO.File]::Open("$dir\ui\index.html", 'Open', 'Read', 'Read')
    $p = Start-Process "$work\Setup-A.exe" '/S' -PassThru -Wait
    $f.Close()
    Check 'a swap that fails half way is undone' ($p.ExitCode -eq 2 -and (Get-Versions) -eq 'BBBBBB' -and (Get-Leftovers) -eq '') "exit $($p.ExitCode) $(Get-Versions) $(Get-Leftovers)"

    # 6. The computer stopped inside an earlier swap: the next install works.
    New-Item -ItemType Directory "$dir\.old", "$dir\.new" | Out-Null; Move-Item "$dir\constellations.dll" "$dir\.old"; 'half' | Set-Content "$dir\.new\x"
    $p = Start-Process "$work\Setup-A.exe" '/S' -PassThru -Wait
    Check 'an install after one that was cut off is whole' ($p.ExitCode -eq 0 -and (Get-Versions) -eq 'AAAAAA' -and (Get-Leftovers) -eq '' -and -not (Test-Path "$dir\x")) "exit $($p.ExitCode) $(Get-Versions) $(Get-Leftovers)"

    # 7. Uninstall keeps the profile.
    New-Item -ItemType Directory -Force $profileDir | Out-Null; 'mine' | Set-Content "$profileDir\history"
    Start-Process "$dir\uninstall.exe" '/S' -Wait
    foreach ($i in 1..50) { if (-not (Test-Path $dir)) { break }; Start-Sleep -Milliseconds 100 }
    Check 'uninstall removes the program and keeps the profile' (-not (Test-Path $dir) -and -not (Test-Path $uninst) -and -not (Test-Path $desktop) -and (Test-Path "$profileDir\history"))
} finally {
    Get-Process constellations -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$dir\*" } | Stop-Process -Force
    foreach ($x in $dir, $profileDir, "$menu\$name", "$menu\$name.lnk", $desktop, $uninst, "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\$name.exe", $work) {
        if (Test-Path $x) { Remove-Item $x -Recurse -Force -ErrorAction SilentlyContinue }
    }
}
if ($script:failed) { Write-Host "$($script:failed) FAILED"; exit 1 }
Write-Host 'Installer: all passed'
