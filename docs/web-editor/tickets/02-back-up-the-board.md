# 02: Back up the task board

**Milestone:** Setup

**What to build:** The board can be recovered if its server fails or its data is deleted.

**Blocked by:** None (can start after the plan is approved)

**Runs on:** Coordinator server

**Areas:** `ops-board`

**Spec:** Team setup and documentation only

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] A scheduled job makes a consistent copy of the board data, including its database and attachments. Copying a live database file directly does not meet this criterion.
- [ ] Copies are kept on a second machine that the owner chooses. Old copies are removed by a stated rule that the owner has approved.
- [ ] A restored copy opens on a separate port with the same tasks, states, and attachments. The live board is not changed by this test.
- [ ] Private notes outside the repository record the recovery steps.
