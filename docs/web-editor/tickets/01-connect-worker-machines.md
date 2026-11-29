# 01: Set up the PC

**Milestone:** Setup

**What to build:** After setup, the Windows computer can take tickets, build the project, and test real browsers. It needs no more routine help from the owner. Ticket 41 sets up the MacBook Pro.

**Blocked by:** None (can start after the plan is approved)

**Runs on:** PC, with the owner

**Areas:** `ops-workers`

**Spec:** T1, T3

**Owner:** Needed for the PC part of the setup session

## Acceptance criteria

- [ ] On the PC, Git, the Rust version that the workspace needs, Node 22.18 or later, and an agent that reads `AGENTS.md` are installed. The PC has push access to the fork.
- [ ] On the PC, `board whoami` shows the same board identity as on the coordinator. Every agent has its own profile name, and no profile is used on two computers.
- [ ] On the PC, a practice ticket goes through every handoff step in the plan, including a return for changes. `tasks claim --ready --wait` finds a ticket only when it is assigned to that profile. Another profile is refused when it tries to claim the ticket.
- [ ] On the PC, a release build of the CLI and the existing tests have been run. The ticket thread lists every failure.
- [ ] The ticket thread records the PC's OS version, memory, CPU and GPU core counts, and browser versions, and the commands that found them.
- [ ] Before the session, the coordinator lists every step that needs the owner. This includes the GitHub settings for ticket 03 and the backup connection for ticket 02. The session finishes each step that can be done then. If a setting cannot be turned on yet, the owner approves the exact change and gives any needed access. The coordinator makes that change later without another session.
- [ ] On the PC, an agent opens, controls, and closes Chrome and Edge on Windows with no help. Each browser reports a hardware GPU.
- [ ] The owner approves permission settings that cover the plan's normal commands. Agents never bypass permission checks. The results show which planned commands still ask for permission.
- [ ] After its process stops, and after the PC restarts and the owner signs in, each PC worker starts again and finds its unfinished ticket. The settings that keep the PC awake and unlocked during browser tests have the owner's approval and are recorded.
