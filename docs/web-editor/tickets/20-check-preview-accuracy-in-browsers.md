# 20: Check preview accuracy in every supported browser

**Milestone:** 3. GPU accuracy

**What to build:** The preview meets its accuracy limits in every supported browser, not just in the desktop app.

**Blocked by:** [14: Test the first page on both test computers](14-test-first-page-on-hardware.md); [19: Render 40 MP photos on the GPU](19-support-40mp-on-the-gpu.md)

**Runs on:** PC and Mac

**Areas:** `refs`, `web-bench`

**Spec:** A4, A5, O1, story 20

**Owner:** Not needed. If G1 applies, add the evidence to the review pack

## Acceptance criteria

- [ ] One command runs the reference cases, including photo-sized cases, through the web GPU engine in each browser. It saves the results.
- [ ] Every supported browser on both test computers meets the limits in the spec. A failure opens a new ticket that blocks this one.
- [ ] Random effects are compared with the statistical checks in A4.
- [ ] O1 is answered for every supported setup.
