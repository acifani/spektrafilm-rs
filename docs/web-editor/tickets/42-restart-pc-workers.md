# 42: Restart the PC workers automatically

**Milestone:** Setup

**What to build:** Each PC worker starts again without help and continues its unfinished ticket. This work does not hold up coding.

**Blocked by:** [01: Set up the PC](01-connect-worker-machines.md)

**Runs on:** PC, with the owner for the restart test

**Areas:** `ops-workers`

**Spec:** T3

**Owner:** Needed for the sign-out and restart tests, at a quiet time

## Acceptance criteria

- [ ] After its process stops, and after the PC restarts and the owner signs in, each PC worker starts again and finds its unfinished ticket. The settings that keep the PC awake and unlocked during browser tests have the owner's approval and are recorded.
