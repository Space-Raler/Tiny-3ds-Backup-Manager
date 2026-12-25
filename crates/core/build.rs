// SPDX-License-Identifier: GPL-3.0-only

//! When TINY3DS_EMBED_TOOLS names a folder, its files are packed into the
//! program. That makes the Windows build a single portable .exe.

use std::{env, fmt::Write as _, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=TINY3DS_EMBED_TOOLS");

    let mut list = String::from("const EMBEDDED: &[(&str, &[u8])] = &[\n");
    if let Some(dir) = env::var_os("TINY3DS_EMBED_TOOLS").filter(|v| !v.is_empty()) {
        // relative paths start at the workspace root
        let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
        let dir = manifest.join("../..").join(dir);
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut files = fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("TINY3DS_EMBED_TOOLS {}: {e}", dir.display()))
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .collect::<Vec<_>>();
        files.sort();
        assert!(!files.is_empty(), "TINY3DS_EMBED_TOOLS folder is empty");
        for path in files {
            let name = path.file_name().unwrap().to_str().unwrap();
            let full = path.canonicalize().unwrap();
            writeln!(list, "    ({name:?}, include_bytes!({full:?})),").unwrap();
        }
    }
    list.push_str("];\n");

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("embedded.rs");
    fs::write(out, list).unwrap();
}
