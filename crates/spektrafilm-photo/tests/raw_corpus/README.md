# RAW decoder checks

Run the synthetic tests from the repository root:

```sh
cargo test --locked -p spektrafilm-photo --test raw_demosaic --test raw_calibration
```

With Python 3.11 or newer and `rawpy` installed, run the full suite:

```sh
python3 crates/spektrafilm-photo/tests/raw_corpus/check.py
```

The command verifies each download against the published SHA-256 and caches
the files under `target/raw-corpus`. The catalog lists the license and source
for each sample. Use `--download-only` to verify the downloads without building
or decoding anything.

The command runs the synthetic and desktop tests before decoding the
downloaded files. The desktop test uses a synthetic DNG with a portrait
orientation tag. It marks the missing rotation as an expected failure.

The corpus checks that decoded input is repeatable with one and four threads.
It reports the known X-Trans repeatability error if it occurs. The portrait
sample checks the orientation tag separately from pixel dimensions.

The LibRaw comparison checks alignment using the sensor samples. It reports
crop offsets and differences in sensor values before comparing demosaicing. Both then compare in camera RGB with no output color
matrix. The per-channel fit measures gain and black-level differences
separately from spatial differences. The reported RGB residuals are
diagnostic because the decoders use different interpolation methods.
