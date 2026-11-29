# 07: Correct the accuracy and speed documentation

**Milestone:** 1. Accuracy baseline

**What to build:** A reader can trust the accuracy, speed, build, and file-layout information in the documentation.

**Blocked by:** [06: Detect film engine changes with reference images](06-engine-reference-images.md)

**Runs on:** Coordinator server

**Areas:** `readme`

**Spec:** Team setup and documentation only

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] Every conflict in F16 is resolved. Each accuracy or speed claim names its evidence, or it is removed.
- [ ] The documentation says which checks do not cover RAW decoding (F15).
- [ ] The file paths, commands, and Rust version in the README match the repository.
