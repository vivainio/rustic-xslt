# Schematron milestone status

The first-milestone workflow in [SCHEMATRON_PLAN.md](SCHEMATRON_PLAN.md) is
**complete**. This is the checkpoint, not a claim of full ISO Schematron support.

## What works

Unmodified SchXslt2 (pinned `bd196454305641f67443816fe83bbc120f30ebe1`) compiles
a Schematron schema to a validator stylesheet. The validator runs on this engine
and produces SVRL. `cargo run --example schematron` does this through the public
library API: it compiles once and validates many documents, takes a phase, applies
step limits, and uses a directory-confined resolver.

Workloads checked (see `tools/workloads/README.md`):

- Small inventory/typical schemas, valid and invalid input, with phases, `let`,
  diagnostics, abstract patterns and relative/fragment includes.
- Upstream SchXslt2 fixtures, including one using an accumulator.
- DocBook xslTNG glossary schema, with Rust and SaxonC agreeing on contexts,
  tests, locations and messages.
- Peppol BIS invoice (94 KB XSLT 2.0-binding schema), valid and mutated.
- HL7 C-CDA 3.0/4.0 schemas and vocabulary, checked on the HL7 example corpus
  (137 files) against fixed-ISO and SchXslt2 compilers.
- NEMSIS and other ISO-compiler workloads.

The Rust test suite (`cargo test --all-features`) passes.

## Known limits and blockers

- Stylesheet-function recursion is bounded by `Limits::max_depth` (default 1000) on targets with
  guarded stack growth (Unix x86-64/AArch64). Other targets keep conservative fixed caps (13
  function levels, 2 for instruction-bodied functions) and can still report `XPDY0130`.
- Select-based accumulators work on unstreamed trees only. Sequence-constructor
  accumulator rules and record-streamed accumulators are unsupported.
- Repeated queries re-traverse the tree; large documents are slow without
  the pattern/descendant caches and need `--max-steps` raised.
- DTDs are rejected by the XML parser, so unparsed entities and DTD-backed
  entities are unsupported.
- SchXslt2 with `queryBinding` XPath 1.0 has a reported binding limitation;
  an opt-in compatibility mode exists for ISO-compiler schemas.
- Streaming, schema-aware XSLT and 2025-only Schematron features are out of scope.
- Errors surface as diagnostics and are never reported as a valid document.
  Pipelines can opt in to rejecting inputs that match no schema rule.

## Not re-verified since the later engine changes

After this report the engine gained namespace nodes, static parameters, shadow attributes,
`xsl:merge`, deeper function recursion and stable document order. The external probes below have
not been re-run since.

## Not re-verified at this checkpoint

The external probes need checkouts under `/tmp/xslt-workloads` (SchXslt2, DocBook,
HL7 examples, ISO compiler, SaxonC), which are not present now. Re-run them via
`tools/workloads/README.md` before quoting numbers.

## Decision

Stop adding Schematron probes and XSLT error-code increments. Next work is
chosen from measured conformance (QT3 / XSLT suites) and the structural limits
above; see [PLAN.md](PLAN.md).
