# 28: Compare before and after, and view detail at 100%

**Milestone:** 5. Full editor

**What to build:** A person can compare a photo before and after edits. They can also zoom and move around it, and check grain and halation at export scale.

**Blocked by:** [17: Check preview accuracy in every supported browser](17-check-preview-accuracy-in-browsers.md); [27: Put the main controls first and keep the rest under Advanced](27-organize-the-controls.md)

**Runs on:** PC and Mac

**Areas:** `web-view`

**Spec:** U2, T5, story 16, story 17

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] **Before** shows the decoded photo without film effects, converted correctly for the screen. The choice of exposure and the method are written down and approved by the owner.
- [ ] In the 100% view, one image pixel covers one physical screen pixel. This is tested on both a standard and a high-density screen.
- [ ] The same area of a full-size f64 export matches the 100% view within the limits for each effect. Grain and glare pass the statistical checks. Edges of the visible area match the full render, with no seams.
- [ ] At 40 MP, zooming and moving around work on both test computers without running out of memory. While a sharper area loads, the editor makes that clear.
