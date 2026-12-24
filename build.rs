//! Puts the icon, the manifest and the version into the program.
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=res");
    let out = std::env::var("OUT_DIR").unwrap();
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut numbers: Vec<&str> = version.split(['.', '-']).filter(|p| p.parse::<u16>().is_ok()).collect();
    numbers.resize(4, "0");
    let object = format!("{out}/res.o");
    let made = Command::new("x86_64-w64-mingw32-windres")
        .args(["-c", "65001", "-Ires", &format!("-DNUMBERS={}", numbers.join(",")), &format!("-DVERSION=\\\"{version}\\\""), "res/snipt.rc", "-O", "coff", "-o", &object])
        .status()
        .expect("windres, from the package g++-mingw-w64-x86-64-posix");
    assert!(made.success());
    println!("cargo::rustc-link-arg-bins={object}");
}
