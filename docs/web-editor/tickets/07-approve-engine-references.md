# 07: Approve and save the engine reference images

**Milestone:** 1. Accuracy baseline

**What to build:** Approved native f64 references show when a change affects engine accuracy, and every pull request runs the small cases.

**Blocked by:** [06: Compare film engine output with one command](06-compare-engine-output.md)

**Runs on:** PC or Mac

**Areas:** `refs`

**Spec:** A1, A2, A4, O7, story 34

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] Small references are in the repository. A fixed recipe makes the photo-sized references, and their hashes are recorded. Each reference records its commit, settings, and platform.
- [ ] The native comparison passes on Linux, macOS, and Windows within a documented limit for platform differences. If a platform differs by more, its cause is found before the limit changes.
- [ ] Where the original Python package can run, a recorded comparison with v0.3.2 covers the cases that both support. Any difference is reported to the owner before references are approved.
- [ ] The small cases run on every pull request. A deliberate change to one color channel makes a pull request check fail.
- [ ] The owner approves the references and the 16-bit limit proposed for O7.
