# 27: Save approved RAW reference images

**Milestone:** 4. RAW

**What to build:** Automated checks find any later change to RAW decoding.

**Blocked by:** [26: Open RAW photos the right way up](26-rotate-raw-photos.md)

**Runs on:** PC or Mac

**Areas:** `raw-tests`

**Spec:** A2, R6, story 32, story 34

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] No known RAW failure from ticket 21 is still marked as expected.
- [ ] Each reference decodes the same way on repeated runs, with one thread and with several, on Linux, macOS, and Windows. Any platform difference is explained, and its limit is documented.
- [ ] The owner reviews the before-and-after images before the references are saved.
- [ ] A deliberate demosaicing error makes the check fail.
