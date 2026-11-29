# spektrafilm-rs

Use these documents when their condition applies:

- **Browser editor requirements**: read [the spec](docs/web-editor/spec.md) before you plan, build, or review any part of the browser editor. Cite its IDs in tasks and pull requests.
- **Implementation**: read [the plan](docs/web-editor/plan.md) before you coordinate, claim, or review a browser editor ticket. Then read only the ticket files that your work needs.
- **Evidence**: read [the findings](docs/web-editor/findings.md) before you change the engine, the shaders, RAW decoding, or photo import and export, and before you state an accuracy or speed result.
- **Decisions and their reasons**: read [the ADRs](docs/adr/) before you change where rendering happens, numeric precision, the accuracy target, or RAW output.
- **Vocabulary**: use the terms in [the glossary](GLOSSARY.md) in docs, task titles, test names, and new code. In existing code, `raw` can mean film exposure.

If your work conflicts with one of these documents, stop the work that conflicts. Report the conflict with its ID or ADR number. For ticket work, report it to the coordinator. The coordinator resolves it if the documents already give the answer. G4 in the spec says when the repository owner must decide. For any other work, ask the owner.
