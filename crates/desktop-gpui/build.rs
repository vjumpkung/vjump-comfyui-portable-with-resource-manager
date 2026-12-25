//! Windows executable resources: stack size, window icon and version details.
//! The application manifest is not set here; GPUI already embeds one.

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // GPUI lays out deep element trees on the main thread; 1 MiB is not enough.
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        println!("cargo:rustc-link-arg-examples=/STACK:8388608");
    }

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let icon = manifest.join("../desktop/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    let version = env::var("CARGO_PKG_VERSION").expect("package version");
    let numbers = ["MAJOR", "MINOR", "PATCH"]
        .map(|part| env::var(format!("CARGO_PKG_VERSION_{part}")).expect("version part"))
        .join(",");
    // Resource ID 1 is the icon GPUI gives its windows.
    let script = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "vjumpkung"
      VALUE "FileDescription", "vjumpkung ComfyUI"
      VALUE "FileVersion", "{version}-gpui"
      VALUE "InternalName", "vjumpkung-comfyui-desktop-gpui"
      VALUE "LegalCopyright", "Copyright 2026 vjumpkung. All rights reserved."
      VALUE "OriginalFilename", "vjumpkung-comfyui-desktop-gpui.exe"
      VALUE "ProductName", "vjumpkung-comfyui-desktop-gpui"
      VALUE "ProductVersion", "{version}-gpui"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        // The resource compiler reads `\` as an escape.
        icon = icon.display().to_string().replace('\\', "/"),
    );
    let path = PathBuf::from(env::var_os("OUT_DIR").expect("out dir")).join("app.rc");
    fs::write(&path, script).expect("write the resource script");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_required()
        .expect("compile the resource script");
}
