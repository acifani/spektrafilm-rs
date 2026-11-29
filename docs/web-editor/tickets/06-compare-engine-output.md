# 06: Compare film engine output with one command

**Milestone:** 1. Accuracy baseline

**What to build:** One command renders the small engine test cases and compares the results with provisional native f64 output. Ticket 07 makes the final references.

**Blocked by:** [03: Check every pull request automatically](03-check-every-pull-request.md)

**Runs on:** PC or Mac

**Areas:** `refs`

**Spec:** A4, story 34

**Owner:** Not needed. If G1 applies, add the evidence to the review pack

## Acceptance criteria

- [ ] The small cases start from decoded input and cover the engine cases in the spec's testing decisions. No case depends on a RAW decoder.
- [ ] The comparison reports the maximum difference, the mean difference, the largest 8-bit step, the share of matching values, and the location of the largest difference. Random effects use statistical checks.
- [ ] The command saves full-precision values and records the commit, settings, and platform that made them. Its provisional output is marked as not approved and is not in the repository.
- [ ] A deliberate change to one color channel makes the check fail.
- [ ] Tests prove that the comparison reports each kind of difference correctly. These include values that are not finite and images of different sizes.
