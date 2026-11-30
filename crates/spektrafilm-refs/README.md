# spektrafilm-refs

Generates and checks the native f64 reference images for the film engine.

Each case builds a decoded linear-sRGB input in memory, renders it with the
native f64 CPU engine, and writes the result as a header-less little-endian
`.f64` file next to a `manifest.json`. No photo file, decoder, or RAW reader is
involved. The cases cover small color and black-and-white inputs, spatial
effects at 128x128, and the same color patterns at photo size (2048x1365).

## The recipe

Render the full set, small and photo tiers, from a clean checkout. On Linux,
install `gfortran` and build OpenBLAS for the same CPU type as CI:

```bash
export OPENBLAS_TARGET=haswell # Linux only
cargo run --locked -p spektrafilm-refs --features precision-f64 -- \
  render --out ../spektrafilm-references --data-dir data
```

The recipe and the checks both use the dev build profile. `render` refuses an
output directory inside the repository. The manifest records the git commit and
dirty flag, rustc, platform (`OS-ARCH`), build profile, thread count, the full
runtime params and effective seeds for every case, and a blake3 hash of every
file.

A generated set is provisional: the manifest records `provisional: true` and
`approved: false`. Provisional sets stay outside the repository. To approve a
set, review it and set `provisional: false` and `approved: true` in its
manifest. Then copy the manifest and the small `.f64` files to `references/`.

## The `references/` contract

`references/` holds the approved manifest, which lists every case, and the
`.f64` files for the small cases. The five photo-sized files are about 67 MB
each, so they are not committed. The manifest records their settings and blake3
hashes, and the recipe generates them again.

The `approved_references` test runs on every pull request that changes more
than docs. It fails if:

- the manifest is not approved, omits a case, or lists an unknown one;
- a small file is missing or does not match its recorded hash;
- `references/` holds any other `.f64` file;
- the recorded settings of any case differ from its current settings;
- a fresh render of a small case does not match its file.

Pixel cases must match exactly at 8 bits and within 1 level out of 65,535 at 16
bits, using the rounding of the native 16-bit TIFF export. Random effects use
statistical limits instead.

It does not need or render the photo-sized files. A second test checks that the
comparison passes on a small temporary set, and fails after one color channel
changes.

## Checking photo-sized files

Generate the photo-sized files and compare their hashes with the recorded ones:

```bash
cargo run --locked -p spektrafilm-refs --features precision-f64 -- \
  render --out ../spektrafilm-photo --data-dir data --verify references \
  --case photo_flat --case photo_gradient --case photo_hard_edge \
  --case photo_highlight_patches --case photo_saturated_patches
```

`check --reference references` renders each photo-sized case and compares its
hash. To check files that were already generated, add
`--photo-dir ../spektrafilm-photo`. This checks their hashes, then compares
them with fresh renders.

Hashes compare exact f64 bytes, so they can differ between platforms even when
the images look the same. A mismatch always fails, and the message names both
platforms. `--platform-step-allowance` does not apply to hashes.

## Platform rule

The committed set was made on Linux x86_64. CI checks its small cases there on
every pull request that changes more than docs. After the merge, it also checks
them on Windows x86_64 and macOS arm64. All three use the same limits: pixel
cases match exactly at 8 bits and within 1 level at 16 bits, with no platform
allowance.

When the set was made, two Linux renders of every case were byte-identical. On
Windows and macOS, the small pixel cases differed from the set by at most
4.5e-15, with no difference at 8 or 16 bits. The photo-sized cases were
rendered only on Linux.

The **WebAssembly** CI job runs the same small cases and comparison in Node, on
every pull request that changes more than docs. Its release build runs on one
thread. Pixel cases may differ by at most 1 step at 8 bits and 1 level at 16
bits. Random effects use the same statistical limits as the native check. The
exact list of `.f64` files is checked only by the native test.

Floating-point results can differ between operating systems and CPU
architectures. When the manifest platform differs from the current one, the
`check` command can allow extra pixel steps:

```bash
cargo run --locked -p spektrafilm-refs --features precision-f64 -- \
  check --reference references --data-dir data --platform-step-allowance 1
```

The allowance starts at 0 and is raised only after the cause of a
cross-platform difference is understood. It never relaxes the statistical
limits for random effects or the 16-bit limit (`--max-16bit-step`, 1 by
default).

## Running the checks by hand

```bash
# The same test a pull request runs.
cargo test --locked -p spektrafilm-refs --features precision-f64 \
  --test approved_references -- --nocapture

# The WebAssembly check. It needs Node and a wasm-bindgen-test-runner with the
# same version as the wasm-bindgen crate in Cargo.lock.
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
  cargo test --locked --release --target wasm32-unknown-unknown \
  -p spektrafilm-refs --features precision-f64 --test wasm -- --nocapture

# Compare a set outside the repository. Select cases to skip the photo tier.
cargo run --locked -p spektrafilm-refs --features precision-f64 -- \
  check --reference ../spektrafilm-references --data-dir data --case flat_018
```
