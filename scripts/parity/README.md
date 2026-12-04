# Python ↔ Rust parity harness

Tools for comparing this Rust port with the original Python `spektrafilm`.
They are development scripts, not part of the build.

## Setup

Use Python 3.13 and install the reference package from a checkout:

```bash
python3.13 -m venv /path/to/venv
/path/to/venv/bin/pip install -e /path/to/spektrafilm
```

The current profiles and pipeline follow upstream `main` (version 0.3.4 in
`pyproject.toml`). To compare with the v0.3.2 tag, check that tag out in a
separate worktree and put its `src` directory first on `PYTHONPATH`:

```bash
git -C /path/to/spektrafilm worktree add /path/to/spektrafilm-v032 v0.3.2
PYTHONPATH=/path/to/spektrafilm-v032/src /path/to/venv/bin/python …
```

## Scripts

- `spektra_compare.py <raw> <out_dir> [film] [paper] [max_dim]` decodes a RAW
  file with rawpy to linear ACES2065-1, downsamples it, renders it with the
  Python pipeline, and prints a suggested Rust command. The TIFF is linear
  ACES, so add a params file that sets `io.input_color_space` to `ACES2065-1`,
  and pass the same `--paper`.
- `py_stages.py` dumps per-stage values for five fixed colors, for bisecting a
  difference with the Rust stage probe.
- `py_bisect.py` and `rs_bisect.rs` are one-off diagnostics that read and write
  `/tmp/cmp`. Change the paths before use.

## Recorded comparison (2026-12-04)

Computer: Windows 11 PC, WSL2 Debian 13, Intel i5-13600KF, 32 GB, NVIDIA
RTX 3070.
Rust: commit 9993d70, `spektrafilm-f64` release build, CPU backend.
Python: upstream `main` 3bb2c2d (version 0.3.4) and tag `v0.3.2` c4f2d23.

Input: 192x128 synthetic linear ProPhoto RGB TIFF (a gradient with four color
patches). Settings: auto exposure off; the bare chain has grain, halation, DIR
couplers, glare and unsharp off. The effects case has halation and DIR couplers
on.

| Case | Max diff | Mean diff | Identical channel values |
|---|---|---|---|
| 0.3.4, Kodak Gold 200 + Portra Endura, bare | 1 / 255 | 0.008 / 255 | 99.17 % |
| 0.3.4, Kodak Portra 400 + Crystal Archive, bare | 1 / 255 | 0.009 / 255 | 99.14 % |
| 0.3.4, Kodak Gold 200, scan film | 1 / 255 | 0.002 / 255 | 99.79 % |
| 0.3.4, Kodak Gold 200 + Portra Endura, halation and DIR couplers | 5 / 255 | 0.013 / 255 | 98.78 % |
| 0.3.2, Kodak Gold 200 + Portra Endura, bare | 20 / 255 | 2.28 / 255 | 7.36 % |
| 0.3.2, Kodak Portra 400 + Crystal Archive, bare | 34 / 255 | 2.49 / 255 | 17.66 % |
| 0.3.2, Kodak Gold 200, scan film | 5 / 255 | 0.163 / 255 | 84.88 % |
| 0.3.2, Kodak Gold 200 + Portra Endura, halation and DIR couplers | 21 / 255 | 1.84 / 255 | 23.48 % |

The v0.3.2 rows used a data directory with the v0.3.2 profile JSON files and this
repository's LUT and filter data. Their differences follow upstream changes after
that tag: refitted profiles, spectral upsampling, gamut compression, print
curve morphing, and the vlog exposure fix. The scan-film row is closest because
it skips the print path, which changed most. These comparisons do not change the
accuracy limit.

The 0.3.4 effects row is not explained yet. 32 of its 73,728 channel values
differ by more than one step, all by 2 to 5 steps. The bare chain matches within
one step. Treat the effect comparison as open until the difference is isolated.

Both comparisons start after RAW decoding. They do not test RAW decoding
quality. Each side starts from the same decoded pixels, so a difference here
cannot show a decoding error.
