# 02: Back up the task board

**Milestone:** Setup

**What to build:** The board can be recovered if its server fails or its data is deleted.

**Blocked by:** [01: Set up the Mac and the PC in one session](01-connect-worker-machines.md)

**Runs on:** Coordinator server

**Areas:** `ops-board`

**Spec:** Team setup and documentation only

**Owner:** Not needed. If G1 applies, add the evidence to the review pack

## Acceptance criteria

- [ ] A scheduled job makes a consistent copy of the board data, including its database and attachments. Copying a live database file directly does not meet this criterion.
- [ ] A copy is made every day. The 14 newest copies are kept on the server and on the Windows computer, which catches up when it is next online. Older copies are removed.
- [ ] A restored copy opens on a separate port with the same tasks, states, and attachments. The live board is not changed by this test.
- [ ] Private notes outside the repository record the recovery steps.
