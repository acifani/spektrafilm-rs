# 01: Set up the Mac and the PC in one session

**Milestone:** Setup

**What to build:** After one setup session, the Windows computer and the MacBook Pro can take tickets, build the project, and test real browsers. They need no more routine help from the owner.

**Blocked by:** None (can start after the plan is approved)

**Runs on:** PC and Mac, with the owner

**Areas:** `ops-workers`

**Spec:** T3

**Owner:** Needed for the setup session

## Acceptance criteria

- [ ] On each computer, Git, the Rust version that the workspace needs, Node 22.18 or later, and an agent that reads `AGENTS.md` are installed. Each one has push access to the fork.
- [ ] On each computer, `board whoami` shows the same board identity as on the coordinator. Every agent has its own profile name, and no profile is used on two computers.
- [ ] On each computer, a practice ticket goes through every handoff step in the plan, including a return for changes. `tasks claim --ready --wait` finds a ticket only when it is assigned to that profile. Another profile is refused when it tries to claim the ticket.
- [ ] On each computer, a release build of the CLI and the existing tests have been run. The ticket thread lists every failure.
- [ ] The ticket thread records the OS version, memory, CPU and GPU core counts, and browser versions of each computer, and the commands that found them.
- [ ] Before the session, the coordinator lists every step that needs the owner. This includes the GitHub settings for ticket 03 and the backup connection for ticket 02. The session finishes each step that can be done then. If a setting cannot be turned on yet, the owner approves the exact change and gives any needed access. The coordinator makes that change later without another session.
- [ ] On each computer, an agent opens, controls, and closes each supported browser with no help. Safari on the Mac uses its own remote automation. Each browser reports a hardware GPU. A separate browser engine does not count as Safari.
- [ ] The owner approves permission settings that cover the plan's normal commands. Agents never bypass permission checks. The results show which planned commands still ask for permission.
- [ ] After its process stops, and after the computer restarts and the owner signs in, each worker starts again and finds its unfinished ticket. The settings that keep each computer awake and unlocked during browser tests have the owner's approval and are recorded.
