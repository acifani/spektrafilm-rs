# 16: Check the first browser results against the agreed limits

**Milestone:** 2. Basic working version

**What to build:** The project checks egui, the first preview, and export against the agreed limits. Work that meets its limits continues without waiting for the owner.

**Blocked by:** [14: Test the first page on both test computers](14-test-first-page-on-hardware.md); [15: Measure a 40 MP f64 export in the browser](15-measure-40mp-export.md)

**Runs on:** Coordinator server

**Areas:** `spec`

**Spec:** U4, T7, O2, O4, P4, G4

**Owner:** Not needed. If G1 applies, add the evidence to the review pack

## Acceptance criteria

- [ ] A short summary compares the results from tickets 14 and 15 with O4, T4, T7, and A3. Where a result covers only the first page or export test, the summary says so. It names the later ticket that checks the finished feature.
- [ ] A result within its limits is accepted, and the spec records the answers. If egui fails a required part of O4, or the results show that a limit cannot be met, G4 applies. Work that could still meet the limit continues.
- [ ] If G4 applies, only the tickets that depend on the answer wait. Each one is listed and linked to the question. This ticket can close, and every other ticket can continue.
- [ ] Review 1 is ready for the owner, as the plan describes. No ticket waits for it.
