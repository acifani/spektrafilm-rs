# 03: Check every pull request automatically

**Milestone:** Setup

**What to build:** Each pull request to the fork shows whether the project still builds and passes its tests. A failing pull request cannot be merged.

**Blocked by:** None (can start after the plan is approved)

**Runs on:** Coordinator server (the builds run on GitHub)

**Areas:** `ci`

**Spec:** story 34

**Owner:** Not needed. If G1 applies, add the evidence to the review pack

## Acceptance criteria

- [ ] Pull requests run formatting, lint, build, and test checks. The builds and tests cover Linux, macOS, and Windows, and include the f64 build on at least one of them.
- [ ] Failures that already exist on `main` are fixed, or listed in the ticket thread with their cause. No check is skipped without a recorded reason.
- [ ] A test pull request with a deliberate failure shows a failed check and cannot be merged. It is then closed.
- [ ] The required checks are turned on for the fork's `main` branch. If that needs the owner's account, the setup session in ticket 01 covers the exact change. The coordinator makes it when the checks exist. Until the checks are required, the coordinator merges only when all of them pass.
- [ ] The existing release workflow has not changed.
