# 24: Decode X-T5 photos correctly on the desktop and in the CLI

**Milestone:** 4. RAW

**What to build:** X-T5 photos open in the desktop app and the CLI with clean detail and no woven pattern. The same photo decodes the same way every time.

**Blocked by:** [23: Test the best X-T5 decoders in a browser and choose one](23-choose-the-raw-decoder.md)

**Runs on:** PC or Mac

**Areas:** `loading`, `raw-tests`, `cli`, `desktop`

**Spec:** R4, P6, story 4, story 31, story 32

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] The shared photo loading uses the approved decoder. The demosaicing and repeatability checks from ticket 21 pass for X-Trans files, and they are no longer marked as expected failures.
- [ ] Every file decodes the same way on repeated runs, with one thread and with several.
- [ ] Changes to files from other cameras are measured. The owner reviews them and the X-T5 images side by side.
- [ ] Every camera in the test files that worked before still works. If one does not, the owner decides before merge.
- [ ] The minimum Rust version, the desktop packages, and the license notices match the chosen decoder.
