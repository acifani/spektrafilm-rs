# 12: Keep preview images on the GPU for display

**Milestone:** 2. Basic working version

**What to build:** The GPU engine can return its preview as a texture on a shared device, ready for display.

**Blocked by:** [11: Let the app and the engine share one GPU device](11-use-a-shared-gpu-device.md)

**Runs on:** PC or Mac

**Areas:** `gpu`, `engine`

**Spec:** T6

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The preview path returns a GPU texture with no CPU readback. A test counts readbacks on this path and finds none. Asynchronous readback remains available for tests and export checks.
- [ ] Reading the texture back in a test gives the same pixels as the existing output, within a stated limit for the texture format.
- [ ] The texture's color format and encoding are documented, and a known color tests both.
- [ ] Resizing the preview and changing settings repeatedly do not make GPU memory use keep growing.
