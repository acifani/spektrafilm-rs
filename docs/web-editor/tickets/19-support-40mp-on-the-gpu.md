# 19: Render 40 MP photos on the GPU

**Milestone:** 3. GPU accuracy

**What to build:** The GPU engine can render a 40 MP photo with any setting, or any region of it at full scale, within the limits of the supported GPUs.

**Blocked by:** [18: Make GPU effects match the CPU engine](18-fix-gpu-effects.md)

**Runs on:** PC and Mac

**Areas:** `gpu`, `refs`

**Spec:** T5, T2, story 25

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] A 7728x5152 image renders on both test computers with each effect on alone and with all effects on. This includes highlight boost (F26). If a GPU cannot hold a full frame, regions are rendered with no visible or measured seams.
- [ ] Results at every tested size and region meet the limits from ticket 18. Random effects pass statistical checks and have no seams between regions.
- [ ] Tests use limits just below what each size needs. The engine then uses a smaller region or returns an error that names the limit.
- [ ] Peak GPU memory is measured or calculated, and the method is stated.
