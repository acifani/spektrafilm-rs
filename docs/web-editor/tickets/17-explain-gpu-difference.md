# 17: Explain why GPU effects differ from the CPU

**Milestone:** 3. GPU accuracy

**What to build:** The project knows what causes the difference in F4, and whether it appears on real GPUs and in photo-sized images. This ticket investigates the cause and does not change rendering.

**Blocked by:** [09: Run the f64 engine in WebAssembly and report missing data](09-run-f64-engine-on-the-web.md); [41: Set up the Mac for browser tests](41-set-up-the-mac.md)

**Runs on:** PC, then Mac to confirm

**Areas:** `refs`

**Spec:** A6, O5

**Owner:** Not needed. If G1 applies, add the evidence to the review pack

## Acceptance criteria

- [ ] Results from a real GPU cover the F4 test image and photo-sized images. They show the native f64, CPU f32, and GPU results separately, with their differences.
- [ ] Each stage of the halation chain is compared, and the first stage that differs is identified. Tests separate the averaged widths in F5, the blur method, very small blurs, image edges, and how effects combine.
- [ ] A small test reproduces each confirmed cause. A test fix is tried for each one, and its effect on the difference is recorded. Test fixes are not merged.
- [ ] F4, F5, and O5 are updated. Any difference that is still unexplained is stated.
