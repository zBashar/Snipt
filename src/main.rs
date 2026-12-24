//! Snipt, the program. Everything it does is in the library beside this file, so the tests can reach it too.
#![windows_subsystem = "windows"]

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    std::process::exit(snipt::app::app_main(&args));
}
