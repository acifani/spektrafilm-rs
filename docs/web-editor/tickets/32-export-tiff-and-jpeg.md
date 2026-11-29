# 32: Export 16-bit TIFF and JPEG files

**Milestone:** 6. Export

**What to build:** A person can also export a 16-bit TIFF or a quality-95 JPEG. Both open in other software with the correct color.

**Blocked by:** [31: Export a full-size PNG that matches native f64](31-export-a-png.md)

**Runs on:** PC or Mac

**Areas:** `web-export`

**Spec:** E1, E2, E3, O7, story 22, story 23

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] The TIFF has 16 bits per channel and meets the limit for O7. Before compression, the JPEG pixels meet A3. The encoder's quality is 95, and its color detail setting matches the native CLI or has the owner's approval.
- [ ] Both files have a valid sRGB color profile and no other photo metadata. They open with the correct color in at least two independent programs.
- [ ] Progress, cancellation, errors, and filenames work the same way as for PNG.
