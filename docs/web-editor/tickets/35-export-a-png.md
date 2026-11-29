# 35: Export a full-size PNG that matches native f64

**Milestone:** 6. Export

**What to build:** A person exports the photo they are editing as a full-size PNG with the correct color. They can follow its progress, cancel it, or keep using the editor.

**Blocked by:** [30: Undo, redo, and reset edits](30-undo-redo-and-reset.md)

**Runs on:** PC or Mac

**Areas:** `web-export`

**Spec:** E1, E2, E3, A3, story 21, story 23, story 24

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] Export uses the f64 CPU engine in a browser worker, or another method that the owner approves under G4. It uses a fixed copy of the settings, so later edits do not change it.
- [ ] In every engine reference case from ticket 07, the pixels in the exported file meet A3. Random effects pass the statistical checks. The test reads the exported file, not the image in memory.
- [ ] The PNG has a valid sRGB color profile and carries no other photo metadata. Values are rounded the same way as in the native CLI (F11).
- [ ] The filename follows E3. Characters that are not allowed in filenames are replaced safely.
- [ ] Progress is real. Cancel stops the work, frees its memory, and leaves no partial file. Errors, including too little memory, leave the edit unchanged.
