# 18: Add RAW test files and checks that find decoding errors

**Milestone:** 4. RAW

**What to build:** One command finds RAW decoding errors, including wrong demosaicing, changed highlights, missing rotation, and output that changes between runs.

**Blocked by:** [06: Detect film engine changes with reference images](06-engine-reference-images.md)

**Runs on:** PC or Mac

**Areas:** `raw-tests`

**Spec:** R3, R7, story 34

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The test files include both X-T5 files in F12, other Bayer and X-Trans cameras, DNG files, strong highlights, saturated color, and portrait photos. Each file's source, license, and hash are recorded. The command downloads large files and checks their hashes, and Git does not store them.
- [ ] Synthetic Bayer and X-Trans images with known answers cover flat color, gradients, fine detail, highlights, and edges.
- [ ] An independent LibRaw or `rawpy` decode covers the real files. Differences in exposure, color matrix, crop, and white balance are handled separately from demosaicing.
- [ ] Each file is decoded repeatedly with one thread and with several. Any difference makes the check fail.
- [ ] With the current decoder, the checks detect F12, F13, F14, and F18. These known failures are marked as expected, and no current X-Trans output is saved as a reference.
