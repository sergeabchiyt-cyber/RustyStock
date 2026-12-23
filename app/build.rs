//! Gives the Windows program its icon and the details its properties show.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icon.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut about = winresource::WindowsResource::new();
        about.set_icon("icon.ico");
        about.set("ProductName", "RustyStock");
        // What Task Manager and "Open with" call it.
        about.set("FileDescription", "RustyStock");
        about.set("LegalCopyright", "AGPL-3.0. OpenStock and RustyStock contributors");
        about.compile().expect("the icon couldn't be put in the program");
    }
}
