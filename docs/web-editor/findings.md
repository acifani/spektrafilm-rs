# Browser editor findings

This file is the evidence behind the [browser editor spec](spec.md). Each finding says how it was established:

- **Measured**: a test produced the result. The entry states the test's limits.
- **Code**: the result comes from reading source code and has not been reproduced.

Source references describe commit `9dd59b0` and rawler 0.7.2, unless the entry names another version. When new evidence changes a finding, update the entry and keep its ID.

## Film engine

- **F1. Measured: the f64 CPU engine matches native output in WebAssembly.** The test ran in Node, not in a browser. It used one synthetic 768x512 image, Gold 200 and Portra 400 film, and `kodak_portra_endura` paper. Grain and glare were off. With halation, DIR couplers, and unsharp first off and then on, the largest difference was below 3e-14, and every 8-bit value matched. Multithreaded WebAssembly was not tested.
- **F2. Measured: the WebAssembly engine build needs changes.** These are the dependency features for `rand`, gates around BLAS, a replacement for `std::time::Instant`, and inputs that take bytes instead of file paths. The need for the BLAS gates is inferred, because an earlier build error hid any BLAS failure.
- **F6. Code, with a confirming WebAssembly run: a failed read of the print filter data gives no error.** `NeutralFilters::load` returns an empty database, and the engine uses default filter values. Colors can then be wrong.
- **F8. Measured: engine build sizes.** Gzipped WebAssembly was 357,788 bytes for the f64 CPU build and 448,911 bytes for the f32 GPU build, before `wasm-opt`. The default color table adds 4,769,310 bytes. An archive of all 31 film profiles was about 1.2 MB gzipped. JavaScript and the interface are extra. F19 gives the size of the RAW test build.
- **F17. Measured, rough: the speed of f64 export is a risk.** On a slowed, shared virtual machine, the 768x512 image took about 7.6 s in Node without WebAssembly threads. Native code took about 3.4 s on one Rayon thread. Setup time is excluded. These times do not predict the speed of the test computers.

## GPU

- **F3. Measured on a software GPU only: f32 output with effects off is within 1 step of f64.** In this Gold 200 test, 99.495% of 8-bit values matched. The shaders were changed to a workgroup size of 256.
- **F4. Measured on a software GPU only: GPU effects differ from the CPU.** This test used the F1 image, Gold 200, and the F3 shader change. With halation, DIR couplers, and unsharp on, the largest difference from f64 was 78 steps, and 92.333% of 8-bit values matched. Halation alone differed from CPU f32 by up to 49 steps, and DIR couplers alone differed by up to 2. In the combined run and the halation run, every pixel that differed by more than 2 steps was in the test's edge mask. CPU f32 with all three effects on stayed within 1 step of f64, so scalar f32 precision alone does not explain the difference. The cause is unknown. The image has hard edges and a scale of about 47 um per pixel, so it may not represent photos.
- **F5. Code: the GPU averages blur widths across color channels, and the CPU does not.** `crates/spektrafilm-core/src/pipeline.rs` says that it mirrors `apply_halation_um`, but the two differ. By default, the scatter widths differ by channel, and the first halation width is 65 um for all three. At the scale in F4, the averaging is probably too small to explain most of the difference.
- **F7. Measured on a software GPU, and code: GPU limits and waiting need work.** A software GPU with a limit of 256 rejected the original workgroup size of 1024. `scan_spectral.wgsl` uses 8 storage bindings, which equals the default limit. The limits in the supported browsers are unknown. On the web, `wgpu`'s `poll` does nothing, so the blocking device setup and readback must become asynchronous. The `Send + Sync` bound compiled for WebAssembly without atomics. A build with atomics was not tested.

## RAW

- **F12. Measured: the current decoder makes X-T5 photos unusable.** `RawDevelop` sends X-Trans data to PPG, a Bayer demosaic, because `CFA::is_rgb()` does not check the pattern size. On two X-T5 files, the `RawDevelop` output and direct PPG output had matching hashes. On a synthetic 0.5 gray X-Trans image, the average error was about 0.186 in red and blue and 0.040 in green, and 22.2% of red and blue values were zero. A flat Bayer control had no error. Crops of an X-T5 photo show a green woven pattern that LibRaw 0.22.2 output does not have. Only exposure was matched between the crops, so other color differences between them are not evidence of demosaic error.
- **F13. Measured: RAW conversion changes highlights and negative values before the film engine runs.** `map_3ch_to_rgb` converts to sRGB and then calls `clip_euclidean_norm_avg`. That function sets negative values to zero and changes every pixel that has a channel above 1.0. A reimplementation of the matrix step, followed by rawler's clip, matched native develop output on all seven files tested. On the Nikon D80 file, 5.11% of pixels had a negative channel and 1.17% had a channel above 1.0. For pixels above 1.0, the largest change per pixel averaged 0.274. The amounts vary widely between photos. The X-Trans figures (38.4% of X-T5 pixels and 37.7% of X-T30 II pixels had a negative channel) also include the error in F12, so they do not measure color loss on their own.
- **F14. Code, and measured on one modified DNG: RAW loading ignores the camera's rotation.** Changing the rotation tag on a D80 DNG changed the metadata and left the pixels unchanged. The app's loading code does not rotate images. By source, `RawImage.orientation` is set only for DNG and QTK. RAF rotation must come from `raw_metadata().exif.orientation`, which was readable on the native RAF files tested. No real portrait photo and no WebAssembly run was tested.
- **F15. Code: parity checks start after RAW decoding.** `decode_raw_gui` gives both engines the same decoded input. The Python comparison script uses `rawpy` to decode to ACES2065-1. This package uses rawler to convert to linear sRGB. Engine parity therefore gives no evidence about the quality of RAW decoding.
- **F18. Measured: current X-Trans output can change between runs.** With two threads, five runs on one X-T30 II file gave three different results. All three single-thread runs gave the same result, and so did three two-thread runs on a Bayer D80 file. The cause is inferred: PPG reads pixels through unsafe pointers while other threads write to them.
- **F19. Measured in Node: rawler can decode in WebAssembly, with changes.** The build needs the `js` feature of `uuid`. The test also removed the timer code in PPG and the CRX decoder, because `Instant::now` traps in WebAssembly. Sensor data and developed values then matched native output exactly on six files: DNG (D80), ARW (ILCE-7S), NEF (D40), CR3 (R6), Bayer RAF (X100), and X-Trans RAF (X-T30 II). The X-T30 II comparison used a native result that matched the single-thread output, and both sides have the error in F12. The input can come from memory through `RawSource::new_from_slice`. The 26 MP X-T30 II file used 982 MB of WebAssembly memory. A 40 MP X-T5 file used about 1.2 GB of memory in native code. Its WebAssembly run was stopped by a 1.4 GB limit on the test process, so WebAssembly support for X-T5 files is unproven. The build that decodes and develops was 1,394,799 bytes gzipped, before `wasm-opt`. Two newer files failed in native code: ILCE-7M5 (unknown camera) and Z6_3 (unsupported HE compression).
- **F20. Code, with one measured native check: candidates for the X-Trans fix.** No candidate was built or tested in WebAssembly, and no comparison between candidates was run.
  - rawler 0.7.2 contains a file for `XtransFastDemosaic`, but the crate does not compile it, so it is not available.
  - rawler 0.8.0 (LGPL-2.1) sends 6x6 patterns to the public `XTransBilinearDemosaic`. Its public Markesteijn demosaic is not used by the develop step. Both X-Trans demosaics, PPG, and CRX still call `Instant::now`. The release needs Rust 1.89, and this workspace declares 1.85.
  - LibRaw is a public library, and the copy that was checked includes an LGPL-2.1 license. Other license options were not checked. Its native output had no woven pattern in the F12 crops.
- **F21. Code: the RAW dependencies need cleanup and a license check.** The GUI, the CLI, and `decode_raw_gui` decode RAW with rawler alone. `rawloader` and `imagepipe` are declared but unused. rawler and rawloader declare LGPL-2.1, and imagepipe declares LGPL-3.0-only.

## Photo import and export

- **F9. Code: the desktop app can read a TIFF in the wrong color space.** Opening a RAW or PNG file sets the input color space to sRGB, and opening a TIFF does not reset it (`load_image_from_path` in `crates/spektrafilm-gui/src/main.rs`). The app reads a TIFF as ProPhoto RGB if it is the first file, and as sRGB after a RAW or PNG file. TIFF handling in the CLI still needs a check.
- **F10. Code: JPEG input is not supported.** The CLI rejects JPEG, and the desktop **Open** dialog does not list it. The desktop loader decodes the sRGB curve only for PNG.
- **F11. Code: exports carry no added photo metadata or color profile.** A search of the CLI and desktop code found nothing that copies metadata or embeds a color profile. No exported file was inspected. The CLI rounds exported values with `round_ties_even`, and the desktop **Save** path uses `round`.

## Documentation

- **F16. Code: the documentation conflicts with itself or the repository.** `README.md` reports a maximum difference of 1 step. `scripts/parity/README.md` reports a mean of 5 and a maximum of 14 through printing, and may be out of date. `README.md` claims slider updates at 60 fps on a 6 MP image, and also a preview render of about 250 ms at 6 MP. It lists `tests/` and `docs/upstream-sync.md`, which do not exist. It gives a minimum Rust version of 1.80, and the workspace declares 1.85.

## Evidence locations

The test code and saved results are on local, unpublished spike branches. Spike code must never ship.

- **Engine and GPU (F1 to F4, F7, F17, and the engine sizes in F8)**: `spike/wasm-feasibility` at `e41ff58`. A separate script recalculated nine saved comparisons, including each kind in F1, F3, and F4, and got the same numbers. Large outputs are not committed. The test did not run in a browser, because Chromium could not start its sandbox on the test server. The profile archive size in F8 was measured separately.
- **RAW (F12 to F14 and F18 to F21)**: `spike/raw-wasm` at `eff9892`, in `crates/raw-wasm-spike/evidence`. It includes the X-T5 crops. Separate reruns reproduced the gray test and confirmed the variation in F18. The run counts in F18 come from those reruns. The sample list there omits the two X-T5 files, so their details are below. Both are CC0.
  - raw.pixls.us file 6123 (lossy): SHA-256 `cddd7ae0c43f9280876e5fdcbdf8878718972ebd3d034d8affc8cfc6752d33dc`
  - raw.pixls.us file 6122 (lossless, native tests only): SHA-256 `b2a067e7fda16338f15c2532caa12b238b2415dc1c75a96a6d24d3445cfd0ae3`
