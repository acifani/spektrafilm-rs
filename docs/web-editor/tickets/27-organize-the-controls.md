# 27: Put the main controls first and keep the rest under Advanced

**Milestone:** 5. Full editor

**What to build:** A person finds the main film controls first. Every other control in the desktop app is under **Advanced**.

**Blocked by:** [26: Undo, redo, and reset edits](26-undo-redo-and-reset.md)

**Runs on:** PC or Mac

**Areas:** `web-controls`

**Spec:** U1, P3, story 11, story 12, story 13

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] A checklist made from the desktop app covers every control. Each control is on the web with the same range, default value, and effect. An automated test compares the two lists.
- [ ] The main controls are the ones in U1, in that order.
- [ ] Film choices, matching papers, slide films, and black-and-white development times follow the same rules as the desktop app.
- [ ] All controls can be used with a keyboard and have clear names. Screen reader support follows the decision from ticket 13.
- [ ] The owner reviews the layout on both test computers.
