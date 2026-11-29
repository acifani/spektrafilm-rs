# Spike evidence

These scripts, results, and images support [the findings](../findings.md). They are throwaway test material. Product code must never import or build them.

- `engine/`: the engine test code, the F1 image generator, and the saved comparison results. `changes.patch` holds the changes the test made to the engine.
- `raw/`: the RAW test code, results, sample list, and X-T5 crops. The two X-T5 files are listed in the findings. `rawler-0.7.2.patch` has the test's source changes to the published rawler 0.7.2 crate. Apply it with `patch -p1` in the crate's folder. The test used that copy through a `[patch.crates-io]` entry.
- `interface/`: the egui test page source.
- `hardware/`: the full result behind F25.

Large renders and RAW files are not stored here. The generator makes the engine input again. The sample list and the findings give the RAW file sources and hashes.
