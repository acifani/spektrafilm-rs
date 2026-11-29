# 09: Run the GPU preview engine without blocking the browser

**Milestone:** 2. Basic working version

**What to build:** The GPU engine can start and render without blocking a thread. It can use a GPU device that another part of the app created, and can leave its result on the GPU for display. The desktop app keeps its current output.

**Blocked by:** [08: Run the f64 engine in WebAssembly and report missing data](08-run-f64-engine-on-the-web.md)

**Runs on:** PC or Mac

**Areas:** `gpu`, `engine`

**Spec:** T6, P5, T2

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] One implementation of the preview rendering chain serves the desktop app and the web. A desktop test gives the same output as before this ticket.
- [ ] The caller can supply the device. The engine states the limits that it needs for an image size. If the device is too limited, the engine returns an error that names the limit. Tests cover the default limits in F25.
- [ ] The preview path returns a GPU texture with no CPU readback. A separate asynchronous readback supports tests.
- [ ] The code compiles for the web, and no web path waits on a blocking call.
- [ ] The ticket thread lists every setting that leaves the GPU rendering chain. On the web, each one either works on the GPU or returns an error. None uses the CPU without saying so.
