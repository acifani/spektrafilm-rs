# 16: Decide how to continue after the first browser results

**Milestone:** 2. Basic working version

**What to build:** The owner decides whether to keep egui and the f64 export. The owner also sets targets for opening photos, first previews, and exports. The decisions use the results from both test computers.

**Blocked by:** [14: Test the first page on both test computers](14-test-first-page-on-hardware.md); [15: Measure a 40 MP f64 export in the browser](15-measure-40mp-export.md)

**Runs on:** Coordinator server, with the owner

**Areas:** `spec`

**Spec:** U4, T7, O2, O4, P4

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] A short summary in plain words shows what worked, what failed, and what each option costs. It includes the results from tickets 14 and 15.
- [ ] The spec records the owner's decisions on egui, screen reader support, export precision, and the three targets in T7.
- [ ] If a decision changes the plan, the affected tickets are updated and the owner approves the changes before dependent work starts.
