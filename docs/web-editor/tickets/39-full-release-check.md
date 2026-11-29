# 39: Check the finished editor before release

**Milestone:** 7. Speed and release checks

**What to build:** The owner can decide whether to release, based on checks of the exact build that would be released.

**Blocked by:** [02: Back up the task board](02-back-up-the-board.md); [08: Correct the accuracy and speed documentation](08-correct-accuracy-docs.md); [37: Edit and export 40 MP X-T5 photos from start to finish](37-finish-a-40mp-edit.md); [38: Make the editor quick to load and small to download](38-reduce-load-time-and-size.md)

**Runs on:** PC and Mac, with the owner

**Areas:** `release-evidence`

**Spec:** P1, P4, P6, T1, T2, S1, S3, story 2, story 27, story 31, story 33

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] Each spec decision and user story is matched with evidence from the release build, and each open question has an answer. Anything missing opens a ticket that blocks this one.
- [ ] The checks cover every supported browser on both test computers. They include accuracy, speed, typing, keyboard use, the accessibility decision from ticket 16, and unsupported setups.
- [ ] Records of network requests, browser storage, and exported files support the privacy rules in P1, S1, S2, S3, and E2.
- [ ] Builds of the desktop app and the CLI pass their tests on each system that they support. RAW fixes and export work in both.
- [ ] The license notices cover everything in the web download. Any license question that needs the owner is listed.
