# 39: Check the finished editor before release

**Milestone:** 7. Speed and release checks

**What to build:** Automated checks of the exact release build show that it is ready for the owner's final review.

**Blocked by:** [02: Back up the task board](02-back-up-the-board.md); [08: Correct the accuracy and speed documentation](08-correct-accuracy-docs.md); [37: Edit and export 40 MP X-T5 photos from start to finish](37-finish-a-40mp-edit.md); [38: Make the editor quick to load and small to download](38-reduce-load-time-and-size.md); [41: Set up the Mac for browser tests](41-set-up-the-mac.md); [42: Restart the PC workers automatically](42-restart-pc-workers.md)

**Runs on:** PC and Mac

**Areas:** `release-evidence`

**Spec:** P1, P4, P6, T1, T2, S1, S3, U5, story 2, story 27, story 31, story 33

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] Each spec decision and user story is matched with evidence from the release build, and each open question has an answer. Anything missing opens a ticket that blocks this one.
- [ ] The checks cover every supported browser on both test computers. They include accuracy, speed, typing, keyboard use, the accessibility rules in U5, and unsupported setups.
- [ ] Records of network requests, browser storage, and exported files support the privacy rules in P1, S1, S2, S3, and E2.
- [ ] Builds of the desktop app and the CLI pass their tests on each system that they support. RAW fixes and export work in both.
- [ ] The license notices cover everything in the web download. Any license question for the owner is included in the final review.
