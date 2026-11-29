# Browser editor spec

**Status:** The design is agreed. The first hardware test covered Chrome on the Windows test computer (F25). Milestone 2 tests the other supported setups. The owner approved the [implementation plan](plan.md) on 2026-11-29, which meets G3.

IDs are permanent. To change an entry, get the owner's approval. Approval is not needed to record a result, an answer, or a choice that follows a rule in this spec. Then edit the entry in a pull request that states the reason and links the evidence. Task boards track work and hold discussion. Decisions change only here and in the ADRs.

## Problem statement

Photographers who want spektrafilm's film emulation must install a desktop app or use a command line. Those tools cannot decode X-T5 RAW files correctly today, so photographers with that camera cannot get usable results. A web version is useful only if it keeps the accuracy of the film engine and feels fast.

## Solution

Build an open-source photo editor that runs entirely in the browser. A photographer opens a photo, including a RAW file, and adjusts the film simulation with a responsive preview. They then export a full-resolution file that matches the native f64 reference within the limit in A3. When speed goals compete, editing comes before export.

## User stories

1. As a photographer, I want to open the editor without installing anything, so that I can start from a web page.
2. As a photographer, I want my photos to stay on my device, so that they remain private.
3. As a photographer, I want to open a DNG file, so that I can start from sensor data.
4. As an X-T5 photographer, I want my RAF files decoded with correct color and detail, so that I can use the film simulation.
5. As a photographer, I want linear highlights to reach the film engine, so that it receives the light that the camera recorded.
6. As a photographer, I want portrait photos to open upright, so that I do not need to rotate them.
7. As a photographer, I want to open TIFF, PNG, and JPEG files, so that I can use photos that are not RAW files.
8. As a photographer, I want to know that JPEG is a less accurate starting point, so that I can choose a better source.
9. As a photographer, I want the same TIFF to look the same whatever I opened before it, so that I can trust its color.
10. As a photographer, I want a clear error for a file that the editor cannot open, so that I know what went wrong.
11. As a photographer, I want to choose a film and a print paper, so that I can create the look I want.
12. As a photographer, I want the main controls first, so that I can make common edits without searching.
13. As an advanced user, I want every current control to remain available, so that I keep full control.
14. As a photographer, I want the preview to follow my slider changes promptly, so that editing feels direct.
15. As a photographer, I want the first preview soon after I open a photo, so that I can start editing.
16. As a photographer, I want a 100% view, so that I can judge grain and halation at export scale.
17. As a photographer, I want to compare before and after, so that I can judge my edit.
18. As a photographer, I want to undo and redo changes, so that I can experiment safely.
19. As a photographer, I want to reset my edits, so that I can start again.
20. As a photographer, I want the preview to represent the export closely, so that the saved file does not surprise me.
21. As a photographer, I want a full-resolution export, so that I can print or share my photo.
22. As a photographer, I want to choose TIFF, PNG, or JPEG for export, so that the file suits its use.
23. As a photographer, I want exported files to carry a color profile, so that other software shows the intended colors.
24. As a photographer, I want export filenames that name the photo and the film, so that I can identify each version.
25. As an X-T5 photographer, I want to edit and export 40 MP photos, so that I keep my camera's resolution.
26. As a returning user, I want the editor to remember my main settings, so that I can start sooner.
27. As a privacy-conscious user, I want the editor to keep little data, so that it leaves few traces.
28. As a privacy-conscious user, I want to clear everything that the editor saved, so that I control what remains on my device.
29. As a user with an unsupported setup, I want a clear explanation, so that I know why the editor cannot run.
30. As a user, I want an error when film data does not load, so that I never export wrong colors without knowing.
31. As a desktop or CLI user, I want my tool to keep working and to receive the shared RAW fixes, so that I get correct results too.
32. As the owner, I want to review color changes as before-and-after images, so that I can review them together without holding up work, and nothing is released without my approval.
33. As the owner, I want measured results from real computers, so that published speed claims are true.
34. As a contributor, I want automated checks against reference images, so that I can detect a change in accuracy.

## Implementation decisions

### Product

- **P1.** Rendering stays in the browser, and photos are never uploaded ([ADR-0001](../adr/0001-render-in-the-browser.md)).
- **P2.** The product is a finished editor for photographers. An internal boundary separates the engine from the interface.
- **P3.** The current desktop interface is the starting point, and the web design can move away from it.
- **P4.** A polished result on a few setups takes priority over wide support.
- **P5.** Work stays in this repository under its existing GPL-3.0 license. Keep changes to the shared engine small and separate from the web app, so that they can be offered upstream. The MVP does not depend on upstream accepting them.
- **P6.** The desktop app and the CLI keep working. New product work goes to the web first. The web and the desktop share the engine, the settings, and the photo-loading rules. They share interface code if O4 supports it, but matching interfaces must not hold back the web design.

### Supported setups and speed

- **T1.** The MVP supports Chrome and Edge on Windows and macOS, and Safari 26 on macOS, all with hardware WebGPU. Firefox, Linux, and phones are best effort.
- **T2.** Without WebGPU, the editor explains the problem. It never switches to a slow preview without saying so.
- **T3.** The test computers are a MacBook Pro with an M5, and a Windows desktop with an Intel i5-13600KF, 32 GB of RAM, and an NVIDIA RTX 3070. Check correctness and measure speed on both. The MacBook Pro is the speed benchmark. Publish speed claims only for tested computers, and do not apply their results to average laptops.
- **T4.** On the MacBook Pro, 95% of slider changes appear within 100 ms on a preview of about 2 MP. This is a target, not a measurement.
- **T5.** The editor opens, edits, and exports 40 MP X-T5 photos.
- **T6.** Preview frames go from the GPU to the screen without a CPU readback. Only export and checks read pixels back. O4 tests whether egui can do this.
- **T7.** On the MacBook Pro, with the editor already loaded, the first preview appears within 1 second of choosing a 2 MP PNG. It appears within 5 seconds of choosing a 40 MP X-T5 RAW file. A 40 MP f64 export with all effects on takes at most 60 seconds. All three times apply to the first run and repeat runs. These are targets, not measurements.

### Accuracy

- **A1.** The film engine target is set by [ADR-0003](../adr/0003-match-spektrafilm.md).
- **A2.** Before browser implementation starts, save engine reference images that begin from decoded input. First fix the TIFF color space (F9), and then generate any reference that starts from a TIFF file. Engine references must not depend on RAW decoding. Save X-Trans references only after the fixes in R4.
- **A3.** Export precision follows [ADR-0002](../adr/0002-gpu-preview-f64-cpu-export.md). With the same decoded input and settings, every 8-bit channel value is within 1 step of the native f64 reference. This limit covers repeatable effects.
- **A4.** Compare repeatable effects pixel by pixel. Compare random effects statistically, because the GPU and CPU use different random generators.
- **A5.** With effects off, the preview is within 1 step of the native f64 reference. With repeatable effects on, alone or combined, every 8-bit channel value is within 2 steps of the native f64 reference.
- **A6.** Explain the GPU effect difference (F4) before you set a limit for it. A limit must never hide an unexplained difference.
- **A7.** If required data does not load, the web app shows an error. It never renders with substitute values (F6).

### Photo input and RAW

- **R1.** The MVP requires RAW support. DNG and X-T5 RAF come first. If RAW decoding cannot run in the browser, the owner decides what happens next.
- **R2.** The MVP also opens 16-bit TIFF, PNG, and JPEG. JPEG needs correct sRGB decoding (F10), and the editor says that JPEG is a less accurate starting point.
- **R3.** The purpose of current RAW output is limited by [ADR-0004](../adr/0004-fix-raw-decoding-on-all-platforms.md). Current X-Trans output is not a valid port check with more than one thread (F18).
- **R4.** Before the MVP ships, the shared code gives X-T5 files a proper X-Trans demosaic, keeps highlights linear, and applies the camera's rotation. To choose a decoder (F20), first remove any option that fails its correctness or repeatability tests, has an incompatible license, or cannot process 40 MP X-T5 files in every supported browser. From the rest, choose the one with the best image quality compared with an independent decoder. If the quality is equivalent, choose by memory use, then speed, then download size. Output must be the same on every run, whatever the thread count.
- **R5.** Measure the color lost to the linear-sRGB conversion and to clipping negative values, after the X-Trans fix. If the loss is real, fix it before the MVP ships. Compare results with `rawpy`, and allow for expected differences between decoders.
- **R6.** Every change to a reference image needs a recorded reason, before-and-after images, and a review by an agent that did not make the change. G1 covers the owner's review.
- **R7.** Check the license of every test RAW file before it enters the repository. Private photos stay private, because RAW files can contain location data and camera serial numbers.
- **R8.** For a TIFF file, use its embedded color profile. If it has no profile, treat its values as linear ProPhoto RGB, as the CLI does by default. If its profile cannot be used, show a warning and follow the same rule as for a file with no profile.

### Editing

- **U1.** Keep every current control. Film, paper, exposure, print exposure, color filters, grain, and halation come first. The rest go under **Advanced**.
- **U2.** Provide undo and redo, reset, before and after, and a 100% view.
- **U3.** Undo history lasts until the page closes.
- **U4.** Start with egui. If it fails a required part of O4, G4 applies. Missing screen reader support alone does not count as a failure (U5).
- **U5.** The MVP requires keyboard use and clear names for controls. It does not require screen reader support. The editor's documentation lists this as a known limit.

### Export

- **E1.** Export at full resolution in sRGB as 16-bit TIFF, 8-bit PNG, or quality-95 JPEG. Embed an sRGB color profile in all three.
- **E2.** Keep the current photo metadata behavior (F11). The color profile in E1 is an addition.
- **E3.** Suggested filenames contain the photo name and the film name. They contain `f64` only if the export used f64.
- **E4.** Every 16-bit TIFF channel value is within 1 level out of 65,535 of the native f64 reference. This limit covers repeatable effects. A4 covers random effects.

### Saved data and hosting

- **S1.** Between visits, save only the theme, whether **Advanced** is open, the export file type, and the last film and paper. Do not save photos, other edit settings, filenames, or recent files.
- **S2.** **Clear saved data** removes everything in S1, and any offline files.
- **S3.** The editor has no accounts and no analytics. It loads no third-party fonts or scripts.
- **S4.** Keep the app small, let it work offline as much as possible, and leave few traces. Dedicated offline support comes after the MVP and will probably use a service worker that caches files. Its design must settle whether caching is opt-in, because cached files also leave traces.
- **S5.** Host a static site that can send the COOP and COEP headers that multithreaded WebAssembly needs. O6 covers the choice of host.

### Review and release

- **G1.** A change to the interface, reference images, or color output can be merged after its required checks pass and an independent agent reviews it. Color and reference changes need before-and-after images, and interface changes need screenshots. This evidence goes in a review pack. The plan sets the review times, and work continues while a review is open. The final review covers every change that the owner has not accepted. Nothing is released before the owner approves it.
- **G2.** Each release, public deployment, force-push, data deletion, and upstream issue or pull request needs the owner's approval at the time.
- **G3.** Implementation starts only after the owner approves the implementation plan.
- **G4.** Outside the setup session and the review times in the plan, agents ask the owner only in these cases:
  - A spec limit still cannot be met after the cause is known and the practical fixes have been tried.
  - egui fails a required part of O4, or no RAW decoder meets the requirements in R4.
  - A change would remove a feature, a supported setup, or a camera that worked before, or would change another spec decision.
  - A choice would cost money, affect privacy, or raise a license question.
  - An action needs approval under G2, or needs access or permission that only the owner can give.

  Only work that depends on the answer waits. The coordinator combines open questions into one message. Each question has a recommendation and says what is waiting.

## Testing decisions

Tests check results that a person or a caller can observe. They do not check internal structure. Run the same cases through as few seams as possible:

1. **Main seam: decoded input and edit settings go in, and pixels come out.** Run the same cases through the native f64, browser f64, and GPU engines. Compare each with the native f64 reference, using A3 to A6.
2. **Photo-loading seam: file bytes go in, and decoded input and orientation come out.** This seam is separate because the main seam cannot detect decoding errors (F15). Compare native and browser results, check that repeated runs match at different thread counts, and compare X-Trans results with an independent decoder. Include flat color, gradients, fine detail, highlights, saturated color, and portrait orientation.
3. **Browser seam: a person's actions go in, and visible results, saved data, and exported files come out.** Run it on both test computers in the supported browsers. Inspect the exported files and the browser storage.

Engine cases include color and black-and-white films, print and film-scan paths, each repeatable effect alone and combined, hard edges, and photo-sized images. Check random effects statistically. Existing unit tests in the engine crates and the Python comparison scripts are the starting point. No test in the repository compares finished images with saved reference images.

Speed tests record the computer, browser, image size, build type, and thread count. They also record whether each run was a first run or a repeat. Frame intervals alone do not prove T4, because T4 covers the time from a slider change to its visible result.

## Out of scope

- Crop. The film format and the image dimensions set pixel size, so a basic crop would change the scale of grain and halation. Crop needs its own design.
- Batch editing, local adjustments, shareable presets, and a "set as default film" option.
- Display P3 export and an option to keep photo metadata.
- Dedicated offline support, a published package, and server rendering.
- Comparison with measurements of real film.

## Further notes

### Open questions

- **O1.** Does the GPU engine start, compile every original shader, and render correctly in each supported browser? F25 answers the limit and shader compilation parts for Chrome on the Windows test computer. Milestone 2 checks the other supported setups. On every setup, it also checks engine startup, rendering, and photo-sized output, including halation.
- **O2.** How long do the first preview and a 40 MP f64 export take, and how much memory do they use, with and without threads? Milestone 2 measures them. T7 sets the targets.
- **O3.** Which decoder or demosaic replaces the current X-Trans path, and can it process a 40 MP X-T5 file within browser memory limits? F12 to F14 and F18 to F20 contain the evidence. The final choice follows R4.
- **O4.** Can egui run the real controls on WebGPU, show a GPU texture without a CPU readback, and meet T4 with an acceptable download size? F22 to F25 contain the evidence so far. Milestone 2 finishes the check on every supported setup. It also checks keyboard use and records any screen reader gaps (U5).
- **O5.** What causes F4, and does it happen on real GPUs at photo size? Milestone 3 answers these questions. A5 sets the limit.
- **O6.** Which host should serve the editor, and what do its logs record? The owner decides before release.
- **O7.** Answered: E4 sets the accuracy limit for 16-bit TIFF export.
- **O8.** Answered: R8 sets the color rule for TIFF files.

### Milestones

1. **Accuracy baseline.** Fix F9, save the engine references, add automated checks, and correct the documentation in F16.
2. **Basic working version.** Open, render, and display a photo in the browser. Answer O1, O2, and O4 on the PC. Finish the Mac parts before release.
3. **GPU accuracy.** Answer O5, and fix the cause of F4.
4. **RAW.** Deliver R1 and R3 to R7.
5. **Full editor.** Deliver R2, U1 to U3, S1, and S2.
6. **Export.** Deliver E1 to E3, and prove T5 and A3.
7. **Speed and release checks.** Test on both computers, and answer O6. G2 covers release.

If a check fails in milestone 2, follow G4. The RAW milestone can start when milestone 1 provides its automated checks, and it can run alongside milestones 2 and 3. The tickets set the exact order and prevent overlapping changes.
