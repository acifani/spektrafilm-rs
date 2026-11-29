# 34: Make the editor quick to load and small to download

**Milestone:** 7. Speed and release checks

**What to build:** The page loads only what it needs, and film data loads when it is needed. After the page and the chosen film have loaded, editing and export work without a connection.

**Blocked by:** [25: Open TIFF, PNG, and JPEG photos in the browser](25-open-tiff-png-and-jpeg.md); [30: Make slider changes meet the 100 ms target](30-meet-the-slider-target.md); [32: Export 16-bit TIFF and JPEG files](32-export-tiff-and-jpeg.md)

**Runs on:** PC or Mac

**Areas:** `web-shell`, `ci`

**Spec:** S3, S4, T7, story 15

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The download is measured by part: engine, RAW decoding, interface, color table, and film profiles. Each part is included for a recorded reason.
- [ ] Automated checks fail if the download grows past a limit based on the measured result. The limit can change only with a recorded reason.
- [ ] First and repeat visits are timed on both test computers, with a stated connection speed.
- [ ] If the connection drops after loading, editing and export still work in every format. If the person needs film data that is not loaded, the editor explains the problem and keeps the current edit.
- [ ] The page still makes no requests to other sites. Accuracy checks still pass on the optimized build.
