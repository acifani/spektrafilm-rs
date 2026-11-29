# 18: Make GPU effects match the CPU engine

**Milestone:** 3. GPU accuracy

**What to build:** Previews with halation, DIR couplers, sharpening, diffusion, and the other repeatable effects closely match the native f64 reference, on the desktop and on the web.

**Blocked by:** [12: Keep preview images on the GPU for display](12-keep-previews-on-the-gpu.md); [17: Explain why GPU effects differ from the CPU](17-explain-gpu-difference.md)

**Runs on:** PC and Mac

**Areas:** `gpu`, `refs`

**Spec:** A5, A6, O5, story 32

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] Each cause from ticket 17 is fixed, and the tests that reproduced it now pass. Comments that describe the old behavior incorrectly are corrected.
- [ ] Each repeatable effect is compared alone and combined with others, on real GPUs and on photo-sized images. With effects off, A5 is met.
- [ ] Every remaining difference has a known cause and its own proposed limit. The owner approves the limits with before-and-after images, and the spec records them.
- [ ] Rendering time before and after the change is recorded on both test computers.
