<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# engine-probe

Milestone 0 probe: do the inference engines build for the Linux and Windows targets with
`cargo zigbuild`, as nodus-guard will? A workspace of its own, outside T0; the `Probe`
workflow builds it on the lab runner when it is started by hand.

- `llama-cpp-2` without OpenMP (llama.cpp's own thread pool: nothing to ship beside the
  program), with `mtmd` (images, for the guard model).
- `ort` with `load-dynamic`: nothing to link; the ONNX Runtime library of the target ships
  next to the program and is found at run time.
- `aarch64-pc-windows-gnullvm`: clang 19 (of the lab machine) refuses this triple, which bindgen passes
  on; the workflow gives bindgen `--target=aarch64-pc-windows-gnu` (same C ABI) through
  `BINDGEN_EXTRA_CLANG_ARGS_aarch64-pc-windows-gnullvm` (the name with underscores is not
  read in this build).
- `build.rs`: on Windows (GNU), ggml names its static libraries `ggml*.a`, without the
  `lib` prefix that `llama-cpp-sys-2` 0.1.161 looks for, so they were not linked. The probe
  links them itself.

Result in a cloud session (2026-12-02, Rust 1.97, zig 0.17.1, cargo-zigbuild 0.24.1): the
four targets build. Linux amd64: 2.1 MB, runs; Windows amd64: 5.6 MB, imports system
DLLs only (UCRT, kernel32…).
