# 30: Undo, redo, and reset edits

**Milestone:** 5. Full editor

**What to build:** A person can undo, redo, and reset edits with buttons or the usual keyboard shortcuts. The history lasts until the page closes.

**Blocked by:** [16: Check the first browser results against the agreed limits](16-check-first-browser-results.md)

**Runs on:** PC or Mac

**Areas:** `web-state`

**Spec:** U2, U3, story 18, story 19

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] All photo edits go through one edit history that uses the engine's shared settings. Interface choices, such as zoom, are not in the history.
- [ ] Dragging a slider adds one step to the history, not one step for each movement. Changes that belong together, such as a film and its matching paper, undo together.
- [ ] A new edit after undo clears the redo steps. Reset can be undone. Opening another photo starts a new history.
- [ ] Closing or reloading the page leaves no edit history in browser storage.
