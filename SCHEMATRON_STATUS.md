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

## Re-verified after the conformance work

After the engine gained namespace nodes, static parameters, shadow attributes, `xsl:merge`,
`fn:serialize`, deeper function recursion and stable document order, the external probes were
re-run against the pinned checkouts (SchXslt2 `bd196454`, DocBook xslTNG 2.8.4, Peppol `5df0eff`,
NEMSIS `17e66ed7`, HL7 C-CDA 2.1 `6d3ed96`, HL7 CDA Examples `76619b2`) with SaxonC cross-checks:

| Probe | Result |
| --- | --- |
| Inventory/typical SchXslt2 fixtures (`schematron.py`) | 17 pass, 1 documented limitation, same as before |
| DocBook xslTNG glossary Schematron (`docbook_schematron.py`) | 29 pass, 0 fail |
| Peppol BIS invoice (`peppol.py`) | upstream example fires 39 rules, no failures; mutated invoice reports `PEPPOL-EN16931-R001` |
| NEMSIS demographics, ISO compiler (`reference_nemsis.py`) | all samples agree with SaxonC; known `path()` limitation unchanged |
| HL7 C-CDA 2.1 (`reference_ccda.py`) | 172 rules fired; expected failure IDs; warnings phase 169 rules, 53 findings |
| HL7 CDA Examples 3.0 / 4.0, errors phase | 3,675 / 3,400 rules fired, 4 failures each, agree with SaxonC |
| HL7 CDA Examples 3.0 warnings phase | 2,501 rules fired, 1,423 failures |
| Fixed-ISO vs SchXslt2 comparison (`compare_cda_compilers.py`) | 137 documents, 1,436 findings, no differences |
| CEN EN16931 UBL rules (`reference_cen.py`) | 51 pass, 0 fail |
| CII binding, 15 upstream and 3 invalid invoices (`reference_cii.py`) | 107 pass, 0 fail |
| SVRL and Schematron-constraints schemas (`reference_svrl.py`) | 16 pass, 0 fail |
| NIEM Schematron-in-XSD rules (`reference_niem.py`) | 12 pass, 0 fail, 1 documented Saxon limitation |
| Peppol scaling (`reference_peppol_scale.py`) | 12 pass, 0 fail |

The DocBook xslTNG stylesheet stages (`run.py`) improved a lot: at the start of the conformance work
2 stages passed or ran and 10 were blocked; now 2 pass, 1 is degraded (XInclude extension) and 10
run to completion (no output oracle) including the **full `docbook.xsl`**, which transforms the
sample article and a richer document (sections, lists, links, a table, code and notes) into
XHTML through its whole `fn:transform` pipeline. Getting there needed namespace nodes,
`fn:transform`, `fn:random-number-generator`, `fn:parse-xml`, static variables visible across
modules in document order, `xsl:import` after `xsl:include` and inside included modules, body-valued
`xsl:iterate` parameters and `processing-instruction(name)` sequence types. The runner fetches the
published `templates.xml` and generated localizations (`tools/workloads/fetch_docbook.py`). There is
still no output oracle for the full stylesheet, so the output was checked by inspection.

## Decision

Stop adding Schematron probes and XSLT error-code increments. Next work is
chosen from measured conformance (QT3 / XSLT suites) and the structural limits
above; see [PLAN.md](PLAN.md).
