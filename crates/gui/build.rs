// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use std::env;
use winresource::WindowsResource;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // Generate Windows resources
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        let mut res = WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set_manifest_file("assets/app.exe.manifest");
        res.compile().unwrap();
    }
}
