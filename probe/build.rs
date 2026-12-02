// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Windows (GNU) builds: ggml names its static libraries `ggml*.a`, without the `lib`
//! prefix that `llama-cpp-sys-2` looks for there, so they are not linked. Link them here.
//! lld-link resolves archives in any order.

use std::path::Path;

fn main() {
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let Ok(cmake) = std::env::var("DEP_LLAMA_GGML_CMAKE_DIR") else {
        return;
    };
    if !windows {
        return;
    }
    let dir = Path::new(&cmake).parent().expect("lib/cmake has a parent");
    println!("cargo:rustc-link-search=native={}", dir.display());
    for name in ["ggml", "ggml-base", "ggml-cpu"] {
        if dir.join(format!("{name}.a")).exists() {
            println!("cargo:rustc-link-lib=static:+verbatim={name}.a");
        }
    }
}
