# 06: Detect film engine changes with reference images

**Milestone:** 1. Accuracy baseline

**What to build:** One command renders the engine test cases, compares them with approved native f64 references, and reports any change in accuracy.

**Blocked by:** [05: Give each TIFF the same color every time](05-fix-tiff-color.md)

**Runs on:** PC or Mac

**Areas:** `refs`

**Spec:** A1, A2, A4, O7, story 34

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] The cases start from decoded input and cover the engine cases in the spec's testing decisions. No case depends on a RAW decoder.
- [ ] References keep full-precision values and record the commit, settings, and platform that made them. The small cases are in the repository. A fixed recipe makes the large cases, and their hashes are recorded.
- [ ] The comparison reports the maximum difference, the mean difference, the largest 8-bit step, the share of matching values, and the location of the largest difference. Random effects use statistical checks.
- [ ] The native comparison passes on Linux, macOS, and Windows within a documented limit for platform differences. If a platform differs by more, its cause is found before the limit changes.
- [ ] A deliberate change to one color channel makes the check fail. The small cases run on every pull request.
- [ ] Where the original Python package can run, a recorded comparison with v0.3.2 covers the cases that both support. Any difference is reported to the owner before references are approved.
- [ ] The owner approves the references and the 16-bit limit proposed for O7.
