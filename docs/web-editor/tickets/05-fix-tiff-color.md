# 05: Give each TIFF the same color every time

**Milestone:** 1. Accuracy baseline

**What to build:** A TIFF looks the same whatever file was opened before it. The desktop app and the CLI follow the same rule for its color space.

**Blocked by:** [04: Load photos through one shared module](04-share-photo-loading.md)

**Runs on:** PC or Mac

**Areas:** `loading`, `desktop`, `cli`

**Spec:** O8, A2, R8, story 9

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] A test that opens a TIFF first, then after a RAW file, and then after a PNG file fails before the fix and passes after it.
- [ ] The color rule follows R8. Tests cover TIFF files with a usable embedded profile, with an unusable one, and with none. Before-and-after images show each change.
- [ ] Tests cover the chosen rule in the desktop app and the CLI. PNG and RAW color has not changed.
- [ ] O8 and F9 are updated with the result.
