//! Embeds the icon, version info and application manifest (PerMonitorV2 DPI awareness, long paths, UTF-8 code
//! page) into the Windows program, like `crates/filemar/build.rs`. GPUI's own manifest (its `windows-manifest`
//! feature) stays off, so there is only one. Nothing to do on other platforms.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/windows/filemar.manifest");
    println!("cargo:rerun-if-changed=../../assets/windows/filemar.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/windows/filemar.ico")
            .set_manifest_file("../../assets/windows/filemar.manifest")
            .set("ProductName", "filemar")
            .set("FileDescription", "filemar file manager")
            .set("OriginalFilename", "filemar.exe");
        res.compile().expect("compiling Windows resources (rc.exe from the Windows SDK)");
    }
}
