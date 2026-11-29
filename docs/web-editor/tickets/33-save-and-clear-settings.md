# 33: Remember the main settings and let people clear them

**Milestone:** 5. Full editor

**What to build:** The editor remembers only the settings in S1. **Clear saved data** removes everything the editor saved.

**Blocked by:** [31: Put the main controls first and keep the rest under Advanced](31-organize-the-controls.md)

**Runs on:** PC or Mac

**Areas:** `web-settings`

**Spec:** S1, S2, S3, story 26, story 27, story 28

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] A browser test opens, edits, and closes a photo, and then checks every type of browser storage. It finds only the items in S1.
- [ ] When the page opens again, it restores those items and uses default values for every other edit. If a saved film or paper no longer exists, the editor uses the defaults and says so.
- [ ] **Clear saved data** empties every type of storage that the editor uses. Nothing is saved again until the person changes a saved setting.
- [ ] Damaged saved data, or blocked storage, does not stop the editor from working.
