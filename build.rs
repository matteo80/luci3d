// Incorpora l'icona nell'eseguibile Windows (packaging/icona/luci3d.ico).
fn main() {
    println!("cargo:rerun-if-changed=packaging/icona/luci3d.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/icona/luci3d.ico");
        res.compile().expect("icona Windows non incorporata");
    }
}
