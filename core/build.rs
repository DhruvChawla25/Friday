// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Compiles the small XPC shim on macOS. Nothing to do on other systems.

fn main() {
    println!("cargo:rerun-if-changed=src/link_shim.c");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("src/link_shim.c")
            .flag("-fblocks")
            .warnings_into_errors(true)
            .compile("friday_link_shim");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=framework=Security");
    }
}
