# 07: Check and save the engine reference images

**Milestone:** 1. Accuracy baseline

**What to build:** Native f64 references show when a change affects engine accuracy, and every pull request runs the small cases.

**Blocked by:** [05: Give each TIFF the same color every time](05-fix-tiff-color.md); [06: Compare film engine output with one command](06-compare-engine-output.md)

**Runs on:** PC or Mac

**Areas:** `refs`

**Spec:** A1, A2, A4, O7, E4, story 34

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] Small references are in the repository. A fixed recipe makes the photo-sized references, and their hashes are recorded. Each reference records its commit, settings, and platform.
- [ ] The native comparison passes on Linux, macOS, and Windows within a documented limit for platform differences. If a platform differs by more, its cause is found before the limit changes.
- [ ] Where the original Python package can run, a recorded comparison with v0.3.2 covers the cases that both support. Each difference is explained, or marked as unexplained in the findings and the review pack. A difference does not change the target in A1.
- [ ] The small cases run on every pull request. A deliberate change to one color channel makes a pull request check fail.
- [ ] A reviewer who did not make the references checks the recipe, the settings, and the images. The comparison tool can check the limit in E4.
