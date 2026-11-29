# 23: Test the best X-T5 decoders in a browser and choose one

**Milestone:** 4. RAW

**What to build:** The project chooses one decoder for the desktop and the web, using the rule in R4 and real browser results. The code in this ticket is a spike.

**Blocked by:** [22: Compare X-T5 decoders on the desktop](22-compare-raw-decoders.md); [41: Set up the Mac for browser tests](41-set-up-the-mac.md)

**Runs on:** PC and Mac

**Areas:** `raw-spike`

**Spec:** R1, R4, O3

**Owner:** Not needed. Add the evidence to the review pack (G1)

## Acceptance criteria

- [ ] Each option from ticket 22 is built for the web. Its download size and its WebAssembly speed and peak memory are recorded on both test computers.
- [ ] In every supported browser on both test computers, the chosen option decodes a 40 MP X-T5 file. Its output matches its own native output within a stated and explained difference. If no option does this, G4 applies.
- [ ] The ticket thread shows how the rule in R4 led to the choice, with matching image crops for every option. The spec records the choice and answers O3.
