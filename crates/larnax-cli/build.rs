//! On Windows, puts the icon and version details into larnax-cli.exe.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icon/larnax.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/icon/larnax.ico")
            .set("ProductName", "Larnax")
            .set("FileDescription", "Larnax command-line test bench")
            .set("CompanyName", "Team Madmen")
            .set("LegalCopyright", "Team Madmen. GPL-3.0-or-later.")
            .set("OriginalFilename", "larnax-cli.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon or version info in the exe: {e}");
        }
    }
}
