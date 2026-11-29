# 25: Keep highlights and saturated color from RAW photos

**Milestone:** 4. RAW

**What to build:** The film engine receives linear highlights from RAW photos. If the sRGB conversion loses real color, the engine also receives that color.

**Blocked by:** [12: Keep preview images on the GPU for display](12-keep-previews-on-the-gpu.md); [24: Decode X-T5 photos correctly on the desktop and in the CLI](24-decode-x-t5-correctly.md)

**Runs on:** PC or Mac

**Areas:** `loading`, `raw-tests`, `engine`

**Spec:** R4, R5, story 5, story 32

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] Values above 1.0 stay linear until they reach the film engine. Synthetic and real tests cover this, and the highlight failure from ticket 21 no longer occurs. Clipped sensor values are handled separately and documented.
- [ ] After the X-Trans fix, the color lost to the sRGB conversion and to clipped negative values is measured on every test file. The measurement includes how visible the loss is after the film engine.
- [ ] If the loss is real, the shared code uses a wider color space, and the results are compared with `rawpy` as R5 describes. If not, the evidence and the reason to make no change are recorded.
- [ ] The engine references from ticket 07 have not changed. The review pack includes before-and-after images.
