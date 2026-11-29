# 41: Set up the Mac for browser tests

**Milestone:** Setup

**What to build:** After setup, the MacBook Pro can take test work, build the project, and test real browsers. It needs no more routine help from the owner. Coding is done on the PC.

**Blocked by:** None (can start when the Mac is available)

**Runs on:** Mac, with the owner

**Areas:** `ops-workers`

**Spec:** T1, T3

**Owner:** Needed for the Mac part of the setup session

## Acceptance criteria

- [ ] On the Mac, Git, the Rust version that the workspace needs, Node 22.18 or later, and an agent that reads `AGENTS.md` are installed. The Mac has push access to the fork.
- [ ] On the Mac, `board whoami` shows the same board identity as on the coordinator. Every agent has its own profile name, and no profile is used on two computers.
- [ ] On the Mac, a practice ticket goes through every handoff step in the plan, including a return for changes. `tasks claim --ready --wait` finds a ticket only when it is assigned to that profile. Another profile is refused when it tries to claim the ticket.
- [ ] On the Mac, a release build of the CLI and the existing tests have been run. The ticket thread lists every failure.
- [ ] The ticket thread records the Mac's OS version, memory, CPU and GPU core counts, and browser versions, and the commands that found them.
- [ ] Before the session, the coordinator lists every step that needs the owner. The session finishes each step that can be done then. If a setting cannot be turned on yet, the owner approves the exact change and gives any needed access. The coordinator makes that change later without another session.
- [ ] On the Mac, an agent opens, controls, and closes Safari 26, Chrome, and Edge with no help. Safari uses its own remote automation. Each browser reports a hardware GPU. A separate browser engine does not count as Safari.
- [ ] The owner approves permission settings that cover the plan's normal commands. Agents never bypass permission checks. The results show which planned commands still ask for permission.
- [ ] After its process stops, and after the Mac restarts and the owner signs in, each Mac worker starts again and finds its unfinished ticket. The settings that keep the Mac awake and unlocked during browser tests have the owner's approval and are recorded.
