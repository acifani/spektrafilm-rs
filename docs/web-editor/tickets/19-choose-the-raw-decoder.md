# 19: Choose how to decode X-T5 photos

**Milestone:** 4. RAW

**What to build:** The owner sees how each realistic decoder option performs on the same photos, and approves one for the desktop and the web. The code in this ticket is a spike.

**Blocked by:** [18: Add RAW test files and checks that find decoding errors](18-raw-test-files-and-checks.md)

**Runs on:** PC and Mac

**Areas:** `raw-spike`

**Spec:** R1, R4, O3

**Owner review before merge or completion:** Yes

## Acceptance criteria

- [ ] The options include rawler 0.8.0 with its default X-Trans method, rawler 0.8.0 with Markesteijn, and LibRaw (F20). If an option cannot be built, the reason is recorded.
- [ ] The checks from ticket 18 compare color, detail, artifacts, and repeatability. The comparison also includes native and WebAssembly speed, peak memory, download size, supported cameras, and the license terms for both products.
- [ ] In a supported browser on each test computer, the recommended option decodes a 40 MP X-T5 file. Its output matches its own native output within a stated and explained difference. If no option does this, the owner decides under R1.
- [ ] Any change to the minimum Rust version, and its effect on the desktop builds, is stated.
- [ ] The owner reviews matching image crops. The spec records the choice and answers O3.
