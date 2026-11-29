# spektrafilm-rs

Use these documents when their condition applies:

- **Browser editor requirements**: read [the spec](docs/web-editor/spec.md) before you plan, build, or review any part of the browser editor. Cite its IDs in tasks and pull requests.
- **Implementation**: read [the plan](docs/web-editor/plan.md) before you coordinate, claim, or review a browser editor ticket. Then read only the ticket files that your work needs.
- **Evidence**: read [the findings](docs/web-editor/findings.md) before you change the engine, the shaders, RAW decoding, or photo import and export, and before you state an accuracy or speed result.
- **Decisions and their reasons**: read [the ADRs](docs/adr/) before you change where rendering happens, numeric precision, the accuracy target, or RAW output.
- **Vocabulary**: use the terms in [the glossary](GLOSSARY.md) in docs, task titles, test names, and new code. In existing code, `raw` can mean film exposure.

If your work conflicts with one of these documents, stop. Report the conflict and its ID or ADR number, and wait for the repository owner's decision.
