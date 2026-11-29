# 11: Let the app and the engine share one GPU device

**Milestone:** 2. Basic working version

**What to build:** The GPU engine can use a device that another part of the app created. Before it renders, the engine checks that the device and the settings are supported.

**Blocked by:** [10: Start the GPU engine and read its results without blocking](10-start-and-read-the-gpu-without-blocking.md)

**Runs on:** PC or Mac

**Areas:** `gpu`, `engine`

**Spec:** T2, T6

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The caller can supply the device. The engine states the limits that it needs for an image size. If the device is too limited, the engine returns an error that names the limit. Tests cover the default limits in F25.
- [ ] The ticket thread lists every setting that leaves the GPU rendering chain. On the web, each one either works on the GPU or returns an error. None uses the CPU without saying so.
- [ ] The desktop app gives the same output as before this ticket, with its own device and with a shared one.
