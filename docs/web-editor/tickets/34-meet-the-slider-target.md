# 34: Make slider changes meet the 100 ms target

**Milestone:** 5. Full editor

**What to build:** In the full editor, slider changes appear fast enough to meet T4.

**Blocked by:** [32: Compare before and after, and view detail at 100%](32-compare-and-view-at-100-percent.md); [33: Remember the main settings and let people clear them](33-save-and-clear-settings.md)

**Runs on:** PC and Mac, with the owner

**Areas:** `web-bench`, `gpu`, `web-view`, `web-state`, `refs`

**Spec:** T3, T4, story 14, story 33

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The test from ticket 14 runs on a 2 MP preview in all three Mac browsers. It covers a typical edit, all effects on, and each slider separately. Each result has at least 200 slider changes.
- [ ] In all of those cases, 95% of changes appear within 100 ms on the Mac. If a case cannot meet T4, the owner decides before this ticket closes.
- [ ] Fast dragging shows the newest value, and older renders never replace newer ones. The final image always matches the final slider value.
- [ ] Each speed change has before-and-after results from the same setup, and a profile that shows why it helps. Accuracy checks still pass.
- [ ] The PC results are recorded in the same way.
