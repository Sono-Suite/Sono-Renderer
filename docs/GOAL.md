# Sono-Renderer scope and maintenance goal

Sono-Renderer is a native desktop and browser renderer targeting Sonolus
1.1.5 Watch behavior on Windows, Linux, and browsers. Generic engines and custom resources are supported; no upstream engine ecosystem is required as the default.

Following v1.0.3, the project is in maintenance mode. Practical feature
completeness and chart compatibility do not imply universal or formally
verified Sonolus conformance. Official-client runtime instrumentation is
currently unavailable and is a verification blocker for affected claims, not
automatic evidence of a defect. Full official-client runtime verification is
not mandatory for maintenance or release while the tooling is unavailable.

Further work is limited to reproducible bug fixes, cosmetic corrections,
security and dependency maintenance, upstream compatibility changes, and
explicitly authorized technical-debt, test-infrastructure, or feature work.
Optimization is not a standing objective. Additional native platforms are not
required. Historical unfinished requirements do not authorize implementation.

CI/CD should be proportionate to change risk and scope while comprehensive
release validation remains mandatory. Test quantity alone is not a measure of
correctness or conformance. This document is the sole active project goal.
The historical goal inventory is in [the archive index](archive/README.md).
