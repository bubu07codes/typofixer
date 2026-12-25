fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        let mut res = winres::WindowsResource::new();
        res.set("ProductName", "typofixer");
        res.set(
            "FileDescription",
            "Lightweight instant typo fixer for Windows",
        );
        if std::path::Path::new("assets/icon.ico").exists() {
            res.set_icon("assets/icon.ico");
        }
        if let Err(err) = res.compile() {
            println!("cargo:warning=winres skipped: {err}");
        }
    }
}
