# 04: Load photos through one shared module

**Milestone:** 1. Accuracy baseline

**What to build:** The desktop app, the CLI, and the RAW decode tool load photos through one module that takes file bytes. It returns decoded input, its color space, and its orientation. Apart from error text, people see no difference yet.

**Blocked by:** [01: Connect the Mac and the PC as worker machines](01-connect-worker-machines.md); [03: Check every pull request automatically](03-check-every-pull-request.md)

**Runs on:** PC or Mac

**Areas:** `loading`, `desktop`, `cli`

**Spec:** P6, P2, story 31

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The three programs use the shared module, and their separate copies of the loading code are gone.
- [ ] Before-and-after tests cover TIFF and PNG files and one Bayer RAW file. Pixel values match exactly, and each program applies the same color settings as before. This includes the behavior described in F9.
- [ ] The module reads bytes and needs no file path. Each unsupported or damaged file gives an error that names the problem.
- [ ] `rawloader` and `imagepipe` are removed if nothing uses them (F21).
