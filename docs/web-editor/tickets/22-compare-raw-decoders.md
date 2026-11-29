# 22: Compare X-T5 decoders on the desktop

**Milestone:** 4. RAW

**What to build:** The project has native test results for each realistic X-T5 decoder option, and one or two options to test in a browser. The code in this ticket is a spike.

**Blocked by:** [21: Add RAW test files and checks that find decoding errors](21-raw-test-files-and-checks.md)

**Runs on:** PC or Mac

**Areas:** `raw-spike`

**Spec:** R4, O3

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The options include rawler 0.8.0 with its default X-Trans method, rawler 0.8.0 with Markesteijn, and LibRaw (F20). If an option cannot be built, the reason is recorded.
- [ ] The checks from ticket 21 compare color, detail, artifacts, and repeatability. Native speed, peak memory, and supported cameras are also compared, along with the license terms for both products.
- [ ] Any change to the minimum Rust version, and its effect on the desktop builds, is stated.
- [ ] The ticket thread names one or two options to test in a browser, with the reasons. It also gives the exact version and build steps for each one, and matching image crops.
