fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "MoiraiFlow");
        res.set(
            "FileDescription",
            "MoiraiFlow — Multi-Agent NSE Financial Canvas Studio",
        );
        if let Err(err) = res.compile() {
            panic!("Failed to compile Windows icon resource: {}", err);
        }
    }
}
