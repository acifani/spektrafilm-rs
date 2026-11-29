# 15: Make GPU effects match the CPU engine

**Milestone:** 3. GPU accuracy

**What to build:** Previews with halation, DIR couplers, sharpening, diffusion, and the other repeatable effects closely match the native f64 reference, on the desktop and on the web.

**Blocked by:** [09: Run the GPU preview engine without blocking the browser](09-run-gpu-engine-without-blocking.md); [14: Explain why GPU effects differ from the CPU](14-explain-gpu-difference.md)

**Runs on:** PC and Mac

**Areas:** `gpu`, `refs`

**Spec:** A5, A6, O5, story 32

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] Each cause from ticket 14 is fixed, and the tests that reproduced it now pass. Comments that describe the old behavior incorrectly are corrected.
- [ ] Each repeatable effect is compared alone and combined with others, on real GPUs and on photo-sized images. With effects off, A5 is met.
- [ ] Every remaining difference has a known cause and its own proposed limit. The owner approves the limits with before-and-after images, and the spec records them.
- [ ] Rendering time before and after the change is recorded on both test computers.
