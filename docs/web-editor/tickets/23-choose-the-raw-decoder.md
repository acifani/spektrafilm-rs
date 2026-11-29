# 23: Test the best X-T5 decoders in a browser and choose one

**Milestone:** 4. RAW

**What to build:** The owner chooses a decoder for the desktop and the web, based on image quality and real browser results. The code in this ticket is a spike.

**Blocked by:** [22: Compare X-T5 decoders on the desktop](22-compare-raw-decoders.md)

**Runs on:** PC and Mac

**Areas:** `raw-spike`

**Spec:** R1, R4, O3

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] Each option from ticket 22 is built for the web. Its download size and its WebAssembly speed and peak memory are recorded on both test computers.
- [ ] In a supported browser on each test computer, the recommended option decodes a 40 MP X-T5 file. Its output matches its own native output within a stated and explained difference. If no option does this, the owner decides under R1.
- [ ] The owner reviews matching image crops. The spec records the choice and answers O3.
