# Build Constellations Windows Installer (P9-01, EDGE_CASES §13).
# Staging CEF binaries, UI assets, and packing with NSIS.

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")

Write-Host "=== Step 1: Build release binary ==="
Push-Location $root
try {
    & cargo build --release -p shell
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Release build failed."
        exit 1
    }
} finally {
    Pop-Location
}

Write-Host "=== Step 2: Stage installer payload ==="
$outDir = Join-Path $root "out\installer"
$payloadDir = Join-Path $outDir "payload"

if (Test-Path $payloadDir) {
    Remove-Item -Recurse -Force $payloadDir
}
New-Item -ItemType Directory -Path $payloadDir -Force | Out-Null

# 1. Main executable
Copy-Item (Join-Path $root "target\release\constellations.exe") -Destination $payloadDir

# 2. CEF Runtime DLLs & resources
# cef-dll-sys unpacks the runtime into target\<profile>\build\cef-dll-sys\<hash>\out\cef_windows_x86_64.
# Use the newest folder that holds libcef.dll (release first, then debug).
$cefDirs = @()
foreach ($profileName in 'release', 'debug') {
    $found = Get-ChildItem (Join-Path $root "target\$profileName\build") -Recurse -Filter libcef.dll -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -eq 'cef_windows_x86_64' } |
        Sort-Object LastWriteTime -Descending | ForEach-Object { $_.Directory }
    if ($found) { $cefDirs = @($found); break }
}
if ($cefDirs) {
    $cefDir = $cefDirs[0].FullName
    Write-Host "Found CEF binaries at: $cefDir"
    # Runtime files only (AUDIT-24): the SDK folders, import library and bootstrap tools are build-time.
    $devOnly = @('include', 'cmake', 'libcef_dll', 'CMakeLists.txt', 'archive.json', 'bootstrap.exe', 'bootstrapc.exe', '*.lib')
    Get-ChildItem $cefDir -Force | Where-Object {
        $n = $_.Name
        -not ($devOnly | Where-Object { $n -like $_ })
    } | ForEach-Object { Copy-Item $_.FullName -Destination $payloadDir -Recurse -Force }
} else {
    Write-Error "CEF runtime files (libcef.dll) not found under target\. Nothing to package."
}

# The Visual C++ runtime next to the exe: a fresh Windows install may not have it.
$crt = @("$env:ProgramFiles", "${env:ProgramFiles(x86)}") | ForEach-Object {
    Get-ChildItem "$_\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\vcruntime140*.dll" -ErrorAction SilentlyContinue
}
if (-not ($crt | Where-Object Name -eq 'vcruntime140.dll')) { Write-Error "vcruntime140.dll not found in the Visual Studio redist folder." }
$crt | Where-Object { $_.Name -in 'vcruntime140.dll', 'vcruntime140_1.dll' } |
    Sort-Object FullName | ForEach-Object { Copy-Item $_.FullName -Destination $payloadDir -Force }

# CEF's licence must travel with the binaries (Chromium's is CREDITS.html, the font's is ui\fonts\OFL.txt).
Copy-Item (Join-Path $PSScriptRoot "CEF_LICENSE.txt") -Destination $payloadDir

# 3. UI Assets
$uiDest = Join-Path $payloadDir "ui"
Copy-Item (Join-Path $root "ui") -Destination $uiDest -Recurse -Force

Write-Host "Payload staged at $payloadDir"

Write-Host "=== Step 3: Run NSIS compiler ==="
$nsisExe = Get-Command makensis.exe -ErrorAction SilentlyContinue
if (-not $nsisExe) {
    # Check default install path
    $candidate = "C:\Program Files (x86)\NSIS\makensis.exe"
    if (Test-Path $candidate) {
        $nsisExe = $candidate
    }
}

if ($nsisExe) {
    & $nsisExe (Join-Path $PSScriptRoot "installer.nsi")
    if ($LASTEXITCODE -eq 0) {
        Write-Host "Installer created successfully in out\installer!"
    } else {
        Write-Error "makensis failed."
        exit 1
    }
} else {
    Write-Host "makensis not found on PATH. The installer script is ready at tools\installer\installer.nsi."
    Write-Host "Install NSIS (https://nsis.sourceforge.io/) or let GitHub Actions compile the installer."
}
