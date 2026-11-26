fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/ferromix.ico");
        res.set("ProductName", "FerroMix");
        res.set("FileDescription", "FerroMix — студия видеомикширования");
        if let Err(e) = res.compile() {
            println!("cargo:warning=не удалось встроить иконку: {e}");
        }
    }
}
