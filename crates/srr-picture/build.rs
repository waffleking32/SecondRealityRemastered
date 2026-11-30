//! Embeds the PNGs in `assets/art/` as `$OUT_DIR/art_table.rs`.

use std::fmt::Write;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = root.join("../../assets/art");
    println!("cargo:rerun-if-changed=../../assets/art");
    let mut pngs: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .map(|p| (p.file_stem().unwrap().to_str().unwrap().to_owned(), p))
        .collect();
    pngs.sort();
    let mut src = String::from("pub static TABLE: &[(&str, &[u8])] = &[\n");
    for (name, path) in &pngs {
        let path = path.canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(
            src,
            "    ({name:?}, include_bytes!({:?})),",
            path.to_str().unwrap()
        )
        .unwrap();
    }
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("art_table.rs");
    std::fs::write(out, src).unwrap();
}
