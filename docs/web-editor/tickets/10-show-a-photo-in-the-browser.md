# 10: Open a photo and see its film preview in the browser

**Milestone:** 2. Basic working version

**What to build:** A person opens a PNG in the browser and sees it rendered with a film and a paper. An exposure slider updates the preview. This is the first version of the real editor, not a spike.

**Blocked by:** [09: Run the GPU preview engine without blocking the browser](09-run-gpu-engine-without-blocking.md)

**Runs on:** PC or Mac

**Areas:** `web-shell`, `web-open`, `ci`

**Spec:** P1, P2, P3, T2, T6, A7, S3, story 1, story 2, story 29, story 30

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] The page uses the shared photo loading, the f32 GPU engine, and egui on one WebGPU device. The page requests the limits that the engine needs. The web build leaves out `glow` (F23).
- [ ] Preview frames reach the screen with no CPU readback. Its colors match a known reference color on screen. The ticket thread explains the choice between the sRGB view and the sRGB copy (F25).
- [ ] The page shows a clear message if WebGPU is missing, the GPU is a fallback or too limited, the GPU device is lost, or film data does not load. It never shows a substitute result.
- [ ] During a whole editing session, the page makes no request to another site and sends no photo data. An automated browser test checks this.
- [ ] Every pull request builds the page. One documented command serves it on a test computer with the headers in S5.
