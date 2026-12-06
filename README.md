# spektrafilm-rs

![banner](docs/card.jpg)

A Rust port of [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm) — a spectral simulator for analogue colour film and the print-and-scan chain.

The same spectral integration the original Python project does (RGB → film dye density → enlarger illuminant → print paper → scanner RGB), reimplemented in Rust with a GPU preview and a parity-faithful CPU export. The port aims to match the Python reference at f64 precision.

---

## What it does

- **Spectral pipeline.** Hanatos2025 RGB→raw spectral upsampling, full 81-wavelength film/print/scanner spectral integration, density-curve interpolation, halation, DIR couplers, grain (bit-exact numpy `MT19937` port), glare, output CCTF encoding.
- **Live interactive preview** on the GPU through wgpu.
- **Reference-quality export** on the CPU at f64. On the bare chain, the 8-bit export stays within 1/255 of the current Python reference (see [Parity](#parity)).
- **Decoupled preview + export.** GUI uses f32 GPU for iteration, then shells out to the f64 CPU binary for the final write. The export runs in a worker thread with a cancel button and proper child-process lifecycle.
- **Profiles bundled.** 30+ film and paper profiles in `data/profiles/` — Kodak Gold/Portra/Ektar, Fuji Velvia/Provia, Kodak Endura papers, Fuji Crystal Archive papers.

## Build

Requires Rust stable (≥ 1.85) and the standard system toolchain.

```bash
git clone <this-repo> && cd spektrafilm-rs

# GUI (wgpu preview, eframe)
cargo build --release -p spektrafilm-gui

# f32 CLI — fast batch processor, defaults to GPU backend
cargo build --release -p spektrafilm-cli

# f32 CLI with experimental native CUDA backend option
cargo build --release -p spektrafilm-cli --features spektrafilm-gpu/cuda-backend

# f64 CLI — reference precision (CPU only; WGSL has no f64)
cargo build --release -p spektrafilm-cli --bin spektrafilm-f64 --features precision-f64

# RAW decode helper for the parity harness (same rawler settings as the GUI)
cargo build --release -p spektrafilm-cli --bin decode_raw_gui
```

The GUI auto-detects the f64 binary via `$SPEKTRAFILM_F64_CLI`, then `spektrafilm-f64` next to its own executable, then `spektrafilm-f64` on `PATH`, then `target/release/spektrafilm-f64`.

Windows builds use the WGSL/wgpu backend by default. The CPU fallback path avoids requiring a system OpenBLAS install on Windows, while macOS and Unix-like targets still use native BLAS providers.

WGSL is the default GPU backend and can be selected explicitly with `SPEKTRAFILM_BACKEND=wgpu`. An experimental native CUDA backend can be built with `--features spektrafilm-gpu/cuda-backend` and selected with `SPEKTRAFILM_BACKEND=cuda`. It uses CUDA 12 driver/NVRTC bindings through dynamic loading, so the NVIDIA driver and NVRTC runtime DLLs must be available. Set `SPEKTRAFILM_CUDA_DEVICE=1` (or another zero-based index) to pick a non-default CUDA device. Both GPU paths have a resident preview implementation: front pass, highlight boost, camera diffusion, camera lens blur, halation, DIR couplers, grain, density curves, enlarger diffusion, print/scan spectral reductions, glare, output gamut compression, scanner lens blur, unsharp, and one readback.

### Browser editor

The browser editor is at an early stage. It opens PNG and TIFF photos and shows them as Kodak Gold 200 film printed on Kodak Portra Endura paper. You can change the film exposure by up to 5 EV in either direction. This changes color and tone, but the print keeps the brightness about the same. To make the picture lighter or darker, change the print exposure. A higher value makes it darker. The preview is at most 2048 pixels on its longest side. The editor cannot save photos or open RAW files yet, and it ignores the rotation saved in a photo. Photos stay in the browser. It needs WebGPU on a hardware GPU.

To build the page and serve it at <http://localhost:8080/>, install Node.js 22 or newer, then run:

```bash
rustup target add wasm32-unknown-unknown
node crates/spektrafilm-web/web.mjs
```

If the matching version of `wasm-bindgen` is not installed, the script builds it in `target/`. The local server sends the COOP and COEP headers that multithreaded WebAssembly needs. Use `web.mjs build` to build the page in `target/web/site` without serving it.

To run the browser tests, install Google Chrome, then run:

```bash
node crates/spektrafilm-web/web.mjs build
node crates/spektrafilm-web/web.mjs build --software-gpu
cd crates/spektrafilm-web/browser-test && npm ci && npm test
```

The tests compare the film colors on screen with the CPU engine's colors in `browser-test/film-colors.json`. If a change to the engine is meant to change those colors, update the file with `UPDATE_FILM_COLORS=1 cargo test -p spektrafilm-web`.

The `--software-gpu` build is only for tests. The normal build refuses a GPU that the browser reports as a software fallback.

## Usage

### GUI

```bash
./target/release/spektrafilm-gui [optional/path/to/image.orf]
```

- **Open…** — load a TIFF, PNG, or camera RAW (DNG/CR2/CR3/NEF/ARW/ORF/RW2/etc., decoded via [`rawler`](https://github.com/dnglab/dnglab)).
- **Sliders** — exposure, film format, halation, DIR couplers, grain, glare, scanner, enlarger, output. All live-updating against the GPU preview.
- **Profiles** — film stock and print paper combo boxes; picking a film auto-selects its paired paper (`target_print` in the profile).
- **Zoom** — scroll wheel or trackpad pinch over the preview (cursor-anchored), click-drag to pan, double-click to reset.
- **Export…** — re-runs the pipeline at f64 precision on the CPU and writes a PNG/TIFF/JPEG. Status bar shows elapsed time; **Cancel** kills the child cleanly. Closing the GUI mid-export also kills the child (no orphans).
- **Save…** — write the f32 GPU preview directly (instant, less precise).

### CLI

```bash
# f32 GPU (fast)
./target/release/spektrafilm process input.ORF -o out.png \
    --film kodak_gold_200 --paper kodak_portra_endura --data-dir data

# f32 native CUDA, when built with spektrafilm-gpu/cuda-backend
SPEKTRAFILM_BACKEND=cuda \
    ./target/release/spektrafilm process input.ORF -o out.png \
    --film kodak_gold_200 --paper kodak_portra_endura --data-dir data

# f64 CPU (reference)
SPEKTRAFILM_BACKEND=cpu \
    ./target/release/spektrafilm-f64 process input.ORF -o out.png \
    --film kodak_gold_200 --paper kodak_portra_endura --data-dir data

# Override any params via JSON (matches RuntimeParams struct)
... --params my_params.json

# List available film + paper profiles
./target/release/spektrafilm list-profiles --data-dir data
```

## Parity

The film and paper profiles shared with the upstream `main` tree (version 0.3.4 in its `pyproject.toml`) are byte-identical to the upstream files. The pipeline includes its colour changes: CAT16 adaptation, input and output gamut compression, and print curve morphing.

On a 192x128 synthetic linear ProPhoto RGB image, with the bare chain (grain, halation, DIR couplers, glare and unsharp off), the 8-bit sRGB exports differ as follows:

| Comparison | Max diff | Mean diff | Identical channel values |
|---|---|---|---|
| Current engine vs upstream `main` (0.3.4) | **1 / 255** | 0.008 / 255 | **99.17 %** |

The port began against upstream v0.3.2. A like-for-like comparison turns off gamut compression, which v0.3.2 does not have. With that stage off, two later changes explain the remaining gap when the v0.3.2 profile data is used: the neutral print filter data, and the switch from CAT02 to CAT16 chromatic adaptation in spectral upsampling. With the v0.3.2 profile and filter data, gamut compression off, and `use_cat16 = false`, the bare-chain cases match within 1/255 again. For Gold 200 + Portra Endura the mean is 0.010/255 and 99.05 % of channel values are identical. With the v0.3.2 profiles, the current filter data, and gamut compression off, the same Gold 200 case differs by up to 20/255, and Portra 400 + Crystal Archive by up to 34/255. This comparison does not change the accuracy limit. The [parity harness](scripts/parity/README.md) records the versions, settings, and results, including the scan-film and effect cases.

These checks start after RAW decoding. Both engines receive the same decoded input, so the checks do not test RAW decoding quality.

With grain on, the binomial sampler's rejection step is sensitive to upstream ULP shifts and the rendered grain texture diverges per pixel. This is by design (it matches numpy's behaviour) and produces the same average tone with a different grain pattern.

The LUT path (`use_enlarger_lut` + `use_scanner_lut`, the typical export config) uses a bit-exact port of Python's PCHIP 3D interpolation (`crates/spektrafilm-math/src/pchip3d.rs` ↔ `spektrafilm/utils/fast_interp_lut.py`).

## Implementation notes

- PCHIP LUTs for the enlarger and scanner spectral integrations, as upstream does.
- On macOS, `vForce vvpow` for `10^x` on the spectral chain, and Accelerate BLAS `cblas_dgemm` for the spectral reductions. The BLAS call is not safe to run concurrently, so the matmul is not split across rayon.
- Parallel per-pixel loops in the printing and scanning post-stages.
- The GPU preview uses wgpu compute shaders (`crates/spektrafilm-shaders/wgsl/`). All shaders are f32 because WGSL has no f64. Export runs on the CPU at f64.

## Layout

```
crates/
  spektrafilm-math/    f64 reference math (spectral, interp, PCHIP, RNG, vForce bindings)
  spektrafilm-model/   stochastic + physical models (grain, halation, DIR couplers, glare)
  spektrafilm-core/    pipeline orchestration, profiles, stage definitions
  spektrafilm-gpu/     ComputeBackend trait + CPU (rayon + BLAS) and wgpu backends
  spektrafilm-shaders/ WGSL / Metal / CUDA compute shaders
  spektrafilm-photo/   shared photo loading and RAW decoding
  spektrafilm-cli/     `spektrafilm` (process, list-profiles, export-lut), `spektrafilm-f64`, `decode_raw_gui`
  spektrafilm-gui/     egui/eframe desktop preview
  spektrafilm-refs/    approved reference checks
  spektrafilm-web/     browser editor (egui/eframe on WebGPU)
data/
  profiles/            film + paper JSON profiles (spectral sensitivities, density curves, etc.)
  luts/                Hanatos2025 spectral basis + standard observer CMFs (.npy)
  filters/             neutral-print enlarger filter database
references/            approved f64 reference outputs
scripts/parity/        Python ↔ Rust comparison harness
scripts/               desktop packaging scripts
docs/adr/              architecture decision records
```

## Credits

Original Python implementation by Andrea Volpato — [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm). All spectral data, film/paper profiles, and pipeline architecture come from there. This port owes its existence to Andrea and its work.

The spectral-upsampling LUT (`hanatos2025_*`) is named after [Johannes Hanatos](https://github.com/hanatos), author of [vkdt](https://github.com/hanatos/vkdt), who provided the upstream Python project with the LUT files and sample code that drive the RGB → spectrum step.

PCHIP 3D LUT, MT19937 binomial sampler, and CIE 1931 observer constants are ported from numpy / scipy / scikit-image / colour-science.

Claude code for being this awesome.

## License

GPL-3.0, matching the upstream Python project. See [LICENSE](LICENSE) for the full text.
