//! Lists every file in `assets/`, so the server can carry them inside its binary.

use std::{env, fmt::Write, fs, path::Path};

fn list(dir: &Path, name: &str, out: &mut String) {
    let mut entries: Vec<_> = fs::read_dir(dir).expect("assets/").flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = format!("{name}{}", entry.file_name().to_string_lossy());
        let path = entry.path();
        if path.is_dir() {
            list(&path, &format!("{name}/"), out);
        } else {
            writeln!(out, "    ({name:?}, include_bytes!({path:?})),").expect("a string");
        }
    }
}

fn main() {
    println!("cargo::rerun-if-changed=assets");
    let root = env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let mut out = String::from("&[\n");
    list(&Path::new(&root).join("assets"), "", &mut out);
    out.push_str("]\n");
    let target = env::var("OUT_DIR").expect("cargo sets it");
    fs::write(Path::new(&target).join("assets.rs"), out).expect("can write to OUT_DIR");
}
