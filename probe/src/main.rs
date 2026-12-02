// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Probe: links llama.cpp and the ONNX Runtime binding, and says so. Built for each
//! target by the `Probe` workflow; run only on the machine that built it.

fn main() {
    let backend = llama_cpp_2::llama_backend::LlamaBackend::init();
    println!(
        "llama.cpp: {}",
        if backend.is_ok() { "ok" } else { "init failed" }
    );
    // `load-dynamic`: the library is found at run time (ORT_DYLIB_PATH); not needed to build.
    println!("ort: linked (load-dynamic)");
}
