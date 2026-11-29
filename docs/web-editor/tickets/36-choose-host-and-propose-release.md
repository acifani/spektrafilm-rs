# 36: Choose a host and propose the release

**Milestone:** 7. Speed and release checks

**What to build:** The owner can compare suitable hosts and approve or reject a public release. This ticket does not publish anything.

**Blocked by:** [35: Check the finished editor before release](35-full-release-check.md)

**Runs on:** Coordinator server, with the owner

**Areas:** `spec`, `release-evidence`

**Spec:** S5, O6, G2, S3, story 1, story 2

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] At least two hosts are compared on the headers in S5, what their logs record and for how long, cost, file size limits, and how to undo a release. The sources are dated.
- [ ] The release build runs in each candidate's local preview or an equivalent local setup. A public or hosted preview needs approval under G2.
- [ ] The owner chooses a host, and the spec records the answer to O6.
- [ ] The release proposal names the exact build, known limits, speed results and the computers that produced them, and how to undo the release. The owner's approval or rejection is recorded. Publishing is separate work that needs approval under G2.
