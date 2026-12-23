// Embed the Windows app manifest with the MSVC linker (no extra crate). Without it Chromium
// can't see the real Windows version and the GPU process crashes (found in P0-02).
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=constellations.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The icon, and what Windows shows about the program. `tools/windows_sandbox.ps1` copies
        // both into the program that is installed. Optional: a missing resource compiler only
        // loses these.
        let rc = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"))
            .join("app.rc");
        let version = std::env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION");
        let icon = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("constellations.ico")
            .display()
            .to_string()
            .replace('\\', "\\\\");
        let numbers = version
            .split(['.', '-'])
            .take(3)
            .collect::<Vec<_>>()
            .join(",");
        std::fs::write(
            &rc,
            format!(
                r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Constellations"
      VALUE "ProductName", "Constellations"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "constellations.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
            ),
        )
        .expect("the build folder can be written");
        let _ = embed_resource::compile(&rc, embed_resource::NONE).manifest_optional();
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        // Find `libcef.so` in the program's own folder, so an installed copy needs no
        // LD_LIBRARY_PATH (which would also reach every program the browser starts). Development
        // runs still use LD_LIBRARY_PATH: it is searched first.
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN");
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
        let path = std::path::Path::new(&dir).join("app.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            path.display()
        );
    }
}
