# 37: Edit and export 40 MP X-T5 photos from start to finish

**Milestone:** 6. Export

**What to build:** Automated tests open an X-T5 photo, edit it, check it at 100%, and export it in each format. They run on both test computers.

**Blocked by:** [28: Open DNG and X-T5 photos in the browser](28-open-raw-photos-in-the-browser.md); [34: Make slider changes meet the 100 ms target](34-meet-the-slider-target.md); [36: Export 16-bit TIFF and JPEG files](36-export-tiff-and-jpeg.md)

**Runs on:** PC and Mac

**Areas:** `workflow-tests`

**Spec:** T3, T5, T7, A3, story 21, story 25, story 33

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] The whole task works in every supported browser, and then works again with a second photo without reloading the page. Memory use does not keep growing after repeated use.
- [ ] Opening, the first preview, editing, and each export are measured. On the Mac, they meet T4 and T7. If one does not after its slowest parts are found and improved, G4 applies. The PC results are recorded separately.
- [ ] Each exported file is checked against the native CLI, using the same decoded input and settings. The limits in the spec are met.
- [ ] Every failure opens a new ticket that blocks this one. The results and sample exports are included in the final review.
