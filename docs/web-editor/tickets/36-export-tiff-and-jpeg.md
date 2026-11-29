# 36: Export 16-bit TIFF and JPEG files

**Milestone:** 6. Export

**What to build:** A person can also export a 16-bit TIFF or a quality-95 JPEG. Both open in other software with the correct color.

**Blocked by:** [35: Export a full-size PNG that matches native f64](35-export-a-png.md)

**Runs on:** PC or Mac

**Areas:** `web-export`

**Spec:** E1, E2, E3, E4, story 22, story 23

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] The TIFF has 16 bits per channel and meets E4. Before compression, the JPEG pixels meet A3. The JPEG encoder uses quality 95 and the same color detail setting as the native CLI.
- [ ] Both files have a valid sRGB color profile and no other photo metadata. They open with the correct color in at least two independent programs.
- [ ] Progress, cancellation, errors, and filenames work the same way as for PNG.
