# 33: Edit and export 40 MP X-T5 photos from start to finish

**Milestone:** 6. Export

**What to build:** The owner opens an X-T5 photo, edits it, checks it at 100%, and exports it in each format, on both test computers.

**Blocked by:** [24: Open DNG and X-T5 photos in the browser](24-open-raw-photos-in-the-browser.md); [30: Make slider changes meet the 100 ms target](30-meet-the-slider-target.md); [32: Export 16-bit TIFF and JPEG files](32-export-tiff-and-jpeg.md)

**Runs on:** PC and Mac, with the owner

**Areas:** `workflow-tests`

**Spec:** T3, T5, T7, A3, story 21, story 25, story 33

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] The whole task works in every supported browser, and then works again with a second photo without reloading the page. Memory use does not keep growing after repeated use.
- [ ] Opening, the first preview, editing, and each export are measured and compared with T4 and the targets from ticket 13. The PC results are recorded separately.
- [ ] Each exported file is checked against the native CLI, using the same decoded input and settings. The limits in the spec are met.
- [ ] Every failure opens a new ticket that blocks this one. The owner confirms that the result looks and feels right.
