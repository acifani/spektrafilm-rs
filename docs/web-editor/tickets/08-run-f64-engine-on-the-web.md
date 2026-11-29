# 08: Run the f64 engine in WebAssembly and report missing data

**Milestone:** 2. Basic working version

**What to build:** The f64 CPU engine compiles for the web from shared code and loads all its data from bytes. Missing or damaged data stops the render with a clear error. Native results do not change.

**Blocked by:** [06: Detect film engine changes with reference images](06-engine-reference-images.md)

**Runs on:** PC or Mac

**Areas:** `engine`, `refs`, `ci`

**Spec:** A7, P5, A3, story 30

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] The reference cases from ticket 06 run in WebAssembly and meet A3. This check runs on every pull request.
- [ ] For each required data file, a test removes or damages the file and gets an error that names it. This includes the print filter data (F6).
- [ ] Native references have not changed, including on the platforms that use BLAS.
- [ ] Code that differs by platform is in one small place, and no film calculation is duplicated.
