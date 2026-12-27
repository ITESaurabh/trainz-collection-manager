fn main() {
    slint_build::compile("ui/app.slint").expect("a file in ui has a mistake");

    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "windows") {
        println!("cargo:rerun-if-changed=ui/logo.ico");
        winresource::WindowsResource::new()
            .set_icon("ui/logo.ico")
            // Shown in Task Manager and in the file's properties.
            .set("FileDescription", "Trainz Collection Manager")
            .set("ProductName", "Trainz Collection Manager")
            .compile()
            .expect("the logo could not be put in the .exe");
    }
}
