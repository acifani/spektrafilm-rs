# 17: Check preview accuracy in every supported browser

**Milestone:** 3. GPU accuracy

**What to build:** The preview meets its accuracy limits in every supported browser, not just in the desktop app.

**Blocked by:** [11: Test the first page on both test computers](11-test-first-page-on-hardware.md); [16: Render 40 MP photos on the GPU](16-support-40mp-on-the-gpu.md)

**Runs on:** PC and Mac, with the owner

**Areas:** `refs`, `web-bench`

**Spec:** A4, A5, O1, story 20

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] One action on each browser runs the reference cases, including photo-sized cases, through the web GPU engine and saves the result.
- [ ] Every supported browser on both test computers meets the limits in the spec. A failure opens a new ticket that blocks this one.
- [ ] Random effects are compared with the statistical checks in A4.
- [ ] O1 is answered for every supported setup.
