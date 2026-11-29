# 05: Give each TIFF the same color every time

**Milestone:** 1. Accuracy baseline

**What to build:** A TIFF looks the same whatever file was opened before it. The desktop app and the CLI follow the same rule for its color space.

**Blocked by:** [04: Load photos through one shared module](04-share-photo-loading.md)

**Runs on:** PC or Mac

**Areas:** `loading`, `desktop`, `cli`

**Spec:** O8, A2, story 9

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] A test that opens a TIFF first, then after a RAW file, and then after a PNG file fails before the fix and passes after it.
- [ ] The ticket thread records the owner's decision on O8, with before-and-after images of the options. The decision covers embedded color profiles.
- [ ] Tests cover the chosen rule in the desktop app and the CLI. PNG and RAW color has not changed.
- [ ] O8 and F9 are updated with the result.
