# 26: Open RAW photos the right way up

**Milestone:** 4. RAW

**What to build:** Portrait and upside-down RAW photos open the right way up in the desktop app and the CLI, and they export the same way.

**Blocked by:** [25: Keep highlights and saturated color from RAW photos](25-keep-raw-highlights-and-color.md)

**Runs on:** PC or Mac

**Areas:** `loading`, `raw-tests`

**Spec:** R4, story 6, story 32

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] Tests cover all eight rotation and mirror settings, and real portrait photos from an X-T5 and a DNG. If no freely licensed file exists, a private photo can be used, but it does not enter the repository.
- [ ] Rotation is applied exactly once. The scale of film effects does not change when a photo is rotated.
- [ ] The rotation failure from ticket 21 no longer occurs.
