# 40: Hold the final review, choose a host, and decide on release

**Milestone:** 7. Speed and release checks

**What to build:** In one session, the owner tries the finished editor, reviews its appearance and color changes, chooses a host, and decides whether to release it. This ticket does not publish anything.

**Blocked by:** [39: Check the finished editor before release](39-full-release-check.md)

**Runs on:** Coordinator server, then PC and Mac with the owner

**Areas:** `spec`, `release-evidence`

**Spec:** S5, O6, G2, S3, G1, story 1, story 2

**Owner:** Needed for the final review

## Acceptance criteria

- [ ] The final review pack covers every item that the owner has not yet accepted, and any later change to an accepted item. It also has a short summary, the results from ticket 39, and steps to undo each change.
- [ ] The owner tries the exact release build on both test computers with their own photos. Requested changes become tickets that block this one. After those changes, ticket 39 runs again, and the owner reviews only what changed.
- [ ] At least two hosts are compared on the headers in S5, what their logs record and for how long, cost, file size limits, and how to undo a release. The sources are dated.
- [ ] The release build runs in each candidate's local preview or an equivalent local setup. A public or hosted preview needs approval under G2.
- [ ] The owner chooses a host, and the spec records the answer to O6.
- [ ] The release proposal names the exact build, known limits, speed results and the computers that produced them, and how to undo the release. The owner's approval or rejection is recorded. Publishing is separate work that needs approval under G2.
