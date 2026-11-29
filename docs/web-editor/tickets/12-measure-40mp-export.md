# 12: Measure a 40 MP f64 export in the browser

**Milestone:** 2. Basic working version

**What to build:** The project knows how long a full-size f64 export takes in the browser, how much memory it uses, and how much threads help.

**Blocked by:** [08: Run the f64 engine in WebAssembly and report missing data](08-run-f64-engine-on-the-web.md)

**Runs on:** PC and Mac, with the owner

**Areas:** `web-export`

**Spec:** A3, T5, S5, O2

**Owner review before merge or completion:** Only if the result changes the interface, reference images, or color output (G1)

## Acceptance criteria

- [ ] A browser worker runs the real f64 engine on a 7728x5152 decoded input without freezing the page. If a run fails, the result names the cause and how far it got.
- [ ] Results cover every supported browser on both test computers, with and without threads. They include the thread count, peak memory, and first and repeat runs. The settings match a typical export with all effects on, including grain and glare.
- [ ] Output from smaller versions of the same settings meets A3 with and without threads.
- [ ] The time is split by engine stage, so the slowest stage is known.
- [ ] O2 and the findings are updated with the results and their limits.
