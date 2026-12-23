# Puts together the Windows program that runs with Chromium's sandbox (Q-16).
#   powershell -ExecutionPolicy Bypass -File tools\windows_sandbox.ps1 [-Release] [-Out <folder>] [-ProgramOnly]
# Since CEF 138 the sandbox lives in a small program CEF ships, bootstrap.exe. Named
# constellations.exe it loads constellations.dll, which is our program built as a library. It gets
# our icon, version and manifest, copied from the ordinary constellations.exe.
# -ProgramOnly leaves out CEF's own files (the installer script copies those itself).
param([switch]$Release, [string]$Out, [switch]$ProgramOnly)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$profileName = if ($Release) { 'release' } else { 'debug' }
$target = Join-Path $root "target\$profileName"
if (-not $Out) { $Out = Join-Path $target 'sandboxed' }

Push-Location $root
try {
    $flags = @(); if ($Release) { $flags += '--release' }
    & cargo build -p shell --bin constellations @flags
    if ($LASTEXITCODE -ne 0) { throw 'The program did not build.' }
    & cargo rustc -p shell --lib --crate-type cdylib @flags
    if ($LASTEXITCODE -ne 0) { throw 'The library did not build.' }
} finally { Pop-Location }

$cef = Get-ChildItem (Join-Path $target 'build') -Recurse -Filter bootstrap.exe -ErrorAction SilentlyContinue |
    Where-Object { $_.Directory.Name -eq 'cef_windows_x86_64' } |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $cef) { throw "bootstrap.exe not found under $target\build." }

New-Item -ItemType Directory -Path $Out -Force | Out-Null
# Windows only lets the two work together when both are unsigned or both carry the same signature.
Write-Host "CEF: $($cef.Directory.FullName); bootstrap signature: $((Get-AuthenticodeSignature $cef.FullName).Status)"
$exe = Join-Path $Out 'constellations.exe'
Copy-Item $cef.FullName -Destination $exe -Force
Set-ItemProperty $exe -Name IsReadOnly -Value $false
Copy-Item (Join-Path $target 'constellations_app.dll') -Destination (Join-Path $Out 'constellations.dll') -Force
if (-not $ProgramOnly) {
    $devOnly = @('include', 'cmake', 'libcef_dll', 'CMakeLists.txt', 'archive.json', 'bootstrap.exe', 'bootstrapc.exe', '*.lib')
    Get-ChildItem $cef.Directory.FullName -Force | Where-Object {
        $n = $_.Name
        -not ($devOnly | Where-Object { $n -like $_ })
    } | ForEach-Object { Copy-Item $_.FullName -Destination $Out -Recurse -Force }
}

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class Resources {
    delegate bool NameProc(IntPtr module, IntPtr type, IntPtr name, IntPtr param);
    delegate bool LangProc(IntPtr module, IntPtr type, IntPtr name, ushort lang, IntPtr param);
    [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr LoadLibraryEx(string file, IntPtr reserved, uint flags);
    [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32", EntryPoint = "EnumResourceNamesW")] static extern bool EnumNames(IntPtr module, IntPtr type, NameProc proc, IntPtr param);
    [DllImport("kernel32", EntryPoint = "EnumResourceLanguagesW")] static extern bool EnumLangs(IntPtr module, IntPtr type, IntPtr name, LangProc proc, IntPtr param);
    [DllImport("kernel32", EntryPoint = "FindResourceExW", SetLastError = true)] static extern IntPtr Find(IntPtr module, IntPtr type, IntPtr name, ushort lang);
    [DllImport("kernel32")] static extern IntPtr LoadResource(IntPtr module, IntPtr found);
    [DllImport("kernel32")] static extern IntPtr LockResource(IntPtr loaded);
    [DllImport("kernel32")] static extern uint SizeofResource(IntPtr module, IntPtr found);
    [DllImport("kernel32", EntryPoint = "BeginUpdateResourceW", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr Begin(string file, bool deleteAll);
    [DllImport("kernel32", EntryPoint = "UpdateResourceW", SetLastError = true)] static extern bool Update(IntPtr update, IntPtr type, IntPtr name, ushort lang, byte[] data, uint size);
    [DllImport("kernel32", EntryPoint = "EndUpdateResourceW", SetLastError = true)] static extern bool End(IntPtr update, bool discard);

    class Item { public int Type; public int Id; public string Name; public ushort Lang; public byte[] Data; }
    // Icon, group of icons, version, manifest.
    static readonly int[] Types = { 3, 14, 16, 24 };

    static List<Item> Read(string file) {
        // As data: nothing of the file runs.
        IntPtr module = LoadLibraryEx(file, IntPtr.Zero, 0x2 | 0x20);
        if (module == IntPtr.Zero) throw new Win32Exception();
        var items = new List<Item>();
        foreach (int type in Types) {
            EnumNames(module, (IntPtr)type, (m, t, name, p) => {
                EnumLangs(m, t, name, (m2, t2, n2, lang, p2) => {
                    IntPtr found = Find(m2, t2, n2, lang);
                    byte[] data = new byte[SizeofResource(m2, found)];
                    Marshal.Copy(LockResource(LoadResource(m2, found)), data, 0, data.Length);
                    bool number = ((ulong)n2.ToInt64() >> 16) == 0;
                    items.Add(new Item { Type = type, Id = number ? (int)n2 : 0, Name = number ? null : Marshal.PtrToStringUni(n2), Lang = lang, Data = data });
                    return true;
                }, IntPtr.Zero);
                return true;
            }, IntPtr.Zero);
        }
        FreeLibrary(module);
        return items;
    }

    static void Put(IntPtr update, Item item, byte[] data) {
        IntPtr name = item.Name == null ? (IntPtr)item.Id : Marshal.StringToHGlobalUni(item.Name);
        bool ok = Update(update, (IntPtr)item.Type, name, item.Lang, data, data == null ? 0 : (uint)data.Length);
        int error = Marshal.GetLastWin32Error();
        if (item.Name != null) Marshal.FreeHGlobal(name);
        if (!ok) throw new Win32Exception(error);
    }

    public static string Copy(string from, string to) {
        var old = Read(to);
        var mine = Read(from);
        if (!mine.Exists(i => i.Type == 24)) throw new Exception("no manifest in " + from);
        IntPtr update = Begin(to, false);
        if (update == IntPtr.Zero) throw new Win32Exception();
        foreach (var i in old) if (mine.Exists(m => m.Type == i.Type)) Put(update, i, null);
        foreach (var i in mine) Put(update, i, i.Data);
        if (!End(update, false)) throw new Win32Exception();
        return old.Count + " replaced by " + mine.Count;
    }
}
'@
Write-Host "Resources: $([Resources]::Copy((Join-Path $target 'constellations.exe'), $exe))"
Write-Host "Sandboxed program: $exe"
