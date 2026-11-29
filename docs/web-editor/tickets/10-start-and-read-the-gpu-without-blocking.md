# 10: Start the GPU engine and read its results without blocking

**Milestone:** 2. Basic working version

**What to build:** The GPU preview engine can start, render, and read back its result without blocking a thread. The desktop app keeps its current output.

**Blocked by:** [09: Run the f64 engine in WebAssembly and report missing data](09-run-f64-engine-on-the-web.md)

**Runs on:** PC or Mac

**Areas:** `gpu`, `engine`

**Spec:** P5

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] One implementation of the preview rendering chain serves the desktop app and the web. A desktop test gives the same output as before this ticket.
- [ ] The code compiles for the web, and no web path waits on a blocking call.
- [ ] The asynchronous readback reports GPU errors and a lost device instead of waiting forever. Tests cover both.
