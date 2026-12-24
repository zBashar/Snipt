//! Puts the icon, the manifest and the version into the installer. The version comes from SETUP_VERSION, which the
//! build sets to the version of the program inside.
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=res");
    println!("cargo::rerun-if-changed=app.txt");
    println!("cargo::rerun-if-env-changed=SETUP_VERSION");
    let out = std::env::var("OUT_DIR").unwrap();
    let version = std::env::var("SETUP_VERSION").unwrap_or("0.0.0".into());
    println!("cargo::rustc-env=SETUP_VERSION={version}");
    let about = std::fs::read_to_string("app.txt").unwrap();
    let name = about.lines().find_map(|l| l.strip_prefix("name = ")).unwrap().trim().to_string();
    let icon = std::env::var("SETUP_ICON").unwrap_or("../res/app.ico".into());
    let mut numbers: Vec<&str> = version.split(['.', '-']).filter(|p| p.parse::<u16>().is_ok()).collect();
    numbers.resize(4, "0");
    let object = format!("{out}/res.o");
    let made = Command::new("x86_64-w64-mingw32-windres")
        .args(["-c", "65001", "-Ires", &format!("-DNUMBERS={}", numbers.join(",")), &format!("-DVERSION=\\\"{version}\\\""), &format!("-DNAME=\\\"{name}\\\""), &format!("-DAPPICON=\\\"{icon}\\\""), "res/setup.rc", "-O", "coff", "-o", &object])
        .status()
        .expect("windres, from the package g++-mingw-w64-x86-64-posix");
    assert!(made.success());
    println!("cargo::rustc-link-arg-bins={object}");
}
