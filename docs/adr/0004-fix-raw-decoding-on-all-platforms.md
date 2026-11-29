# Fix RAW decoding on every platform instead of matching current output

The current RAW decoding is wrong for X-Trans sensors and changes highlights and out-of-gamut colors before the film engine runs. Parity checks start from decoded input, so they cannot detect these errors. The project fixes the confirmed problems in code that the desktop app, the CLI, and the browser editor share. RAW output on the desktop therefore changes on purpose.

## Considered options

- **Matching current RAW output in the browser** would make porting simpler, but it would copy the errors and leave X-T5 photos unusable. Current output remains useful only to check that a port behaves the same way.
- **Fixing only the browser** would leave desktop results unchanged, but the two products would give different colors for the same photo.

## Consequences

- Every reference image change needs before-and-after images and an independent review. The owner reviews these images before release, and work continues in the meantime.
- The film engine target does not change (ADR-0003).
