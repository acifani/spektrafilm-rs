# Match the original spektrafilm, not measurements of real film

Film engine accuracy means agreement with the original Python spektrafilm. The port began against v0.3.2 and now carries the upstream 0.3.4 profile, filter, and pipeline changes; the README records both comparisons, and a version difference does not change the accuracy target. The working standard is this package's native f64 reference, which gives every build a repeatable target. A match shows that the port is faithful. It does not show that a simulated film stock looks like the real one, and that claim would need measured exposures or scans with known development and scanning conditions.

## Considered options

- **Measurements of real film** would test the film model itself. This repository has no such dataset, and collecting one is a separate research project.
