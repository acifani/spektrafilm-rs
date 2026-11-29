# 28: Open DNG and X-T5 photos in the browser

**Milestone:** 4. RAW

**What to build:** A person opens a DNG or X-T5 RAW file in the browser, sees progress, and gets a correct film preview. The page stays responsive while it decodes.

**Blocked by:** [16: Decide how to continue after the first browser results](16-milestone-2-decisions.md); [27: Save approved RAW reference images](27-save-raw-reference-images.md)

**Runs on:** PC and Mac

**Areas:** `web-open`, `loading`, `ci`

**Spec:** R1, P1, T5, story 2, story 3, story 4, story 5, story 6, story 10

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] The shared photo loading runs in a browser worker. Its results match the approved references from ticket 27 within their limits.
- [ ] A 40 MP X-T5 file opens in every supported browser on both test computers. The results include the opening time and peak memory, compared with the targets from ticket 16.
- [ ] Opening a second file cancels or replaces the first, and an old result never replaces a newer one.
- [ ] Unsupported cameras, unsupported compression, damaged files, and too little memory each give a different, clear message. The page still works after each one.
- [ ] The page sends no photo data over the network.
