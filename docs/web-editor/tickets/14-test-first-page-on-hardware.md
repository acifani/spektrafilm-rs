# 14: Test the first page on both test computers

**Milestone:** 2. Basic working version

**What to build:** The project knows whether the real page works in every supported browser, how long the first preview takes, and whether egui is good enough to keep.

**Blocked by:** [13: Open a photo and see its film preview in the browser](13-show-a-photo-in-the-browser.md)

**Runs on:** PC and Mac, with the owner

**Areas:** `web-bench`

**Spec:** T1, T3, T4, O1, O2, O4, story 33

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] Results cover Safari, Chrome, and Edge on the Mac, and Chrome and Edge on the PC. Each one records the engine start, shader compilation, GPU limits, rendered output, and any errors.
- [ ] In each browser, the reference cases from ticket 07 run through the GPU engine, including photo-sized halation. The differences are recorded. They do not have to meet A5 yet.
- [ ] A reusable test measures the time from a slider change until the new preview is visible on a 2 MP image. Its method is checked against a known delay. It reports the median, the 95th percentile, the sample count, and first and repeat runs separately. Frame intervals alone do not meet this criterion.
- [ ] The time to open a photo and see its first preview, and the memory used, are recorded for 2 MP and 40 MP inputs. A 40 MP failure is recorded as a result, with its cause if known.
- [ ] Typing, keyboard use, and screen readers are tested with a real person on each operating system. The results include the gaps in F24.
- [ ] O1, O4, and the findings are updated. The result says whether egui passes each part of O4.
