# 29: Open TIFF, PNG, and JPEG photos in the browser

**Milestone:** 5. Full editor

**What to build:** A person can choose or drag in a 16-bit TIFF, PNG, or JPEG and see the correct colors. The editor says that JPEG is a less accurate starting point.

**Blocked by:** [28: Open DNG and X-T5 photos in the browser](28-open-raw-photos-in-the-browser.md)

**Runs on:** PC or Mac

**Areas:** `web-open`, `loading`

**Spec:** R2, R8, story 7, story 8, story 9, story 10

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] Tests with known colors check all three formats. They cover the sRGB curve for JPEG, 8-bit and 16-bit PNG, and the TIFF rule from ticket 05.
- [ ] Files with embedded color profiles follow a stated rule. The editor warns about profiles that it cannot use. Grayscale files, transparent files, and files with a rotation setting follow stated rules and have tests.
- [ ] Choosing a file and dragging it in give the same result.
- [ ] The JPEG message is clear and does not interrupt editing.
- [ ] Damaged and unsupported files give clear messages, and the current photo stays open.
