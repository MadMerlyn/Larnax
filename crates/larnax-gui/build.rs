//! On Windows, puts the icon and version details into larnax.exe, so
//! Explorer, the taskbar and the file's Properties show them.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icon/larnax.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/icon/larnax.ico")
            .set("ProductName", "Larnax")
            .set("FileDescription", "Larnax")
            .set("CompanyName", "Team Madmen")
            .set("LegalCopyright", "Team Madmen. GPL-3.0-or-later.")
            .set("OriginalFilename", "larnax.exe");
        if let Err(e) = res.compile() {
            // Builds still work without the resource compiler, just plainer.
            println!("cargo:warning=no icon or version info in the exe: {e}");
        }
    }
}
