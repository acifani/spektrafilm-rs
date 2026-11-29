# 01: Connect the Mac and the PC as worker machines

**Milestone:** Setup

**What to build:** The Windows computer and the MacBook Pro can each take a ticket from the board, build the project, and report the result. This is a setup ticket, so the owner starts the agents on each computer.

**Blocked by:** [02: Back up the task board](02-back-up-the-board.md)

**Runs on:** PC and Mac, with the owner

**Areas:** `ops-workers`

**Spec:** T3

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] On each computer, Git, the Rust version that the workspace needs, Node 22.18 or later, and an agent that reads `AGENTS.md` are installed. Each one has push access to the fork.
- [ ] On each computer, `board whoami` shows the same board identity as on the coordinator. Every agent has its own profile name, and no profile is used on two computers.
- [ ] On each computer, a practice ticket assigned with `--for` is claimed, renewed, and completed. Another profile is refused when it tries to claim that ticket.
- [ ] On each computer, a release build of the CLI and the existing tests have been run. The ticket thread lists every failure.
- [ ] The ticket thread records the OS version, memory, CPU and GPU core counts, and browser versions of each computer, and the commands that found them.
