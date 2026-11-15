//! Embeds the icon and version info into the Windows program. The application manifest comes from GPUI:
//! `gpui_platform` always turns on gpui's `windows-manifest` feature on Windows (PerMonitorV2 DPI awareness,
//! common controls 6, asInvoker), and a second manifest of our own would be a duplicate resource (CVT1100).
//! Nothing to do on other platforms.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/windows/filemar.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/windows/filemar.ico")
            .set("ProductName", "filemar")
            .set("FileDescription", "filemar file manager")
            .set("OriginalFilename", "filemar.exe");
        res.compile().expect("compiling Windows resources (rc.exe from the Windows SDK)");
    }
}
