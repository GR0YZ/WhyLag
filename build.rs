use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=whylag.ico");
    println!("cargo:rerun-if-changed=whylag.rc");
    if env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        let out = format!("{}/icon.o", env::var("OUT_DIR").unwrap());
        let windres = if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        };
        let status = Command::new(windres)
            .args(["whylag.rc", "-O", "coff", "-o", &out])
            .status()
            .expect("MinGW windres is required");
        assert!(status.success());
        println!("cargo:rustc-link-arg={out}");
    }
}
