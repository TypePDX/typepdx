# TypePDX documentation

TypePDX parses Hearts of Iron IV PDX script losslessly, derives schema tables from the
pinned CWTools configuration, builds a whole-project model, checks it and compiles the typed
`.tpd` language into PDX files. Documentation is split by audience:

- [Reference](reference/) describes observable behaviour: the command line, diagnostics,
  the `.tpd` language, the project and schema model, and the parser contract.
- [Internals](internals/) describes the implementation: crate layout, ownership model,
  pipeline, provenance and test layers.
- [Limitations](limitations.md) lists what is not modelled and where heuristic analyses can
  report false positives. Everything else described in the reference is implemented.
- [CWTools parity and roadmap status](parity.md) records which capabilities are implemented
  and which were deliberately skipped because the required mechanism is too complex or
  error-prone.

Start with the [command line reference](reference/cli.md) and the
[diagnostics list](reference/diagnostics.md).
