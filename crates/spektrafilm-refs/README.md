# spektrafilm-refs

Generates and checks the native f64 reference images for the film engine.

Each case builds a decoded linear-sRGB input in memory, renders it with the
native f64 CPU engine, and writes the result as a header-less little-endian
`.f64` file next to a `manifest.json`. No photo file, decoder, or RAW reader is
involved. The cases cover small color and black-and-white inputs, spatial
effects at 128x128, and the same color patterns at photo size (2048x1365).

## The recipe

Render the full set, small and photo tiers, from a clean checkout:

```bash
cargo run --locked -p spektrafilm-refs --features precision-f64 -- \
  render --out ../spektrafilm-references --data-dir data
```

`render` refuses an output directory inside the repository. The manifest records
the git commit and dirty flag, rustc, platform (`OS-ARCH`), build profile, thread
count, the full runtime params and effective seeds for every case, and a blake3
hash of every file.

A generated set is provisional: the manifest records `provisional: true` and
`approved: false`. Provisional sets stay outside the repository. Approving a
set means reviewing it, setting both fields in its manifest, and committing that
directory as `references/`: `provisional: false` and `approved: true`.

## The `references/` contract

The repository holds one approved set in `references/`: the `.f64` files and a
manifest with `approved: true`. An unapproved set must not be committed.

Every pull request runs the `approved_references` test. It verifies the blake3
hash of every file in the manifest, then renders and compares only the small
cases. Photo-sized cases are hash-verified but not rendered, because a
photo-sized f64 render is too slow to repeat for every change. A manifest case
that this build does not know, or a small case missing from the manifest, fails
so the set is regenerated. While no `references/manifest.json` exists, the test
reports that it has nothing to check and passes.

## Platform rule

A reference is byte-exact on the platform that generated it. Floating-point
results can differ between operating systems and CPU architectures. When the
manifest platform differs from the current one, the `check` command can allow
extra pixel steps:

```bash
cargo run --locked -p spektrafilm-refs --features precision-f64 -- \
  check --reference references --data-dir data --platform-step-allowance 1
```

The allowance starts at 0 and is raised only after the cause of a
cross-platform difference is understood. It never relaxes the statistical
limits for random effects.

## Running the checks by hand

```bash
# The same test a pull request runs.
cargo test --locked -p spektrafilm-refs --features precision-f64 \
  --test approved_references -- --nocapture

# Compare a set outside the repository. Select cases to skip the photo tier.
cargo run --locked -p spektrafilm-refs --features precision-f64 -- \
  check --reference ../spektrafilm-references --data-dir data --case flat_018
```
