fn main() {
    slint_build::compile("ui/app.slint").expect("compile ui");

    // Windows resources: the app icon (Explorer, Start menu, search) and version details.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "Buds Control")
            .set("FileDescription", "Buds Control")
            .set("CompanyName", "aadhi220");
        res.compile().expect("compile Windows resources");
    }
}
