# ADR-0004: XML parsing library and hardening settings

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** NFR-020, NFR-022, NFR-003, FR-001, FR-002, FR-011; research/08 "Parser edge cases"; ARCHITECTURE §9; THREAT_MODEL.md

## Context

SimaticML, L5X and (later) PLCopen/TwinCAT are XML. Customer exports are untrusted input: XXE, entity expansion ("billion laughs"), huge files, deep nesting and attribute floods are realistic attacks against any tool that reads customer-supplied files. We also need exact positions (line/column) for every node, and L5X full-project exports can be large, so a streaming reader is preferable. No supported format needs a DTD (none was seen in 117 public samples; research/08).

## Options

| Option | Licence | Model | Security-relevant facts | Trade-offs |
|---|---|---|---|---|
| **quick-xml** 0.42 | MIT | Pull (streaming) reader/writer, "almost zero-copy", reusable buffers; README claims about 50× faster than xml-rs | Reads only the bytes it is given (no resolver for external resources); exposes the DOCTYPE as an event (`Event::DocType`) that the caller can reject; unescaping of non-predefined entities needs caller code. These API behaviours come from the crate API, not from a security statement in the README, so spike S-09 confirms them with tests | Lower-level API: frontends must handle events and namespaces themselves; byte offsets, not line numbers, so we build a line index |
| **roxmltree** 0.21.3 | MIT OR Apache-2.0 | Read-only DOM | `allow_dtd` defaults to **false** ("for security reasons"); `nodes_limit` option (default unlimited); optional `entity_resolver`; forbids `unsafe`; "must not panic" | Whole document in memory (DOM); convenient navigation and positions; fine for small per-block SimaticML files, less so for large L5X |
| **xml-rs** 1.x | MIT | Pull reader | Supports entities defined in the internal DTD subset; offers limits on name, attribute, text and entity lengths | Slower; internal-subset entity support is attack surface we do not need |

## Decision

**quick-xml**, wrapped by our own crate `lp-xml`, which enforces:

| Setting | Value |
|---|---|
| DOCTYPE | **Reject** the file on any `DocType` event ("DTD not allowed") |
| Entities | Only the 5 predefined entities and numeric character references; any other entity reference → error. No resolver is ever installed |
| External resources | Never; the reader only sees the input bytes |
| Encoding | UTF-8 only; BOM accepted and stripped |
| File size | ≤ 256 MiB per XML file (configurable within a hard ceiling) |
| Depth | ≤ 256 |
| Attributes per element | ≤ 256 |
| Attribute value / text length | ≤ 16 MiB |
| Total elements | ≤ 50 million per file |
| Namespaces | Exact match against known URI patterns; malformed URIs (e.g. wrapped across lines) → "corrupted file" |
| Positions | Byte offset per event + a line-start index → `line:col` in `SourceLoc` |

**roxmltree** (with `allow_dtd = false` and a `nodes_limit`) is allowed **in tests only**, as an independent DOM oracle for differential tests of `lp-xml` and the frontends.

## Consequences

- The XXE and entity-expansion classes are removed by construction (no DTD, no custom entities), not by tuning limits.
- Memory stays proportional to the largest element in flight, not to the file (NFR-003).
- More frontend code than a DOM approach. Mitigation: small typed pull helpers in `lp-xml` (`expect_start("Wire")`, `attr("UId")`).
- All limits are tested by the malicious-file suite and fuzzed (cargo-fuzz targets for `lp-xml` and each frontend; ADR-0014).
- If a future vendor format needs a DTD, it gets its own ADR; the default stays "reject".

## Sources (accessed 2026-12-15)
- quick-xml: https://github.com/tafia/quick-xml (MIT; "high performance xml pull reader/writer"); https://docs.rs/quick-xml/latest/quick_xml/ (version 0.42.0).
- roxmltree: https://github.com/RazrFalcon/roxmltree (MIT/Apache-2.0); https://docs.rs/roxmltree/latest/roxmltree/struct.ParsingOptions.html (`allow_dtd` default false; `nodes_limit`).
- xml-rs: https://github.com/kornelski/xml-rs (MIT; internal-subset entities supported; configurable length limits).
- `docs/research/08-format-samples.md` "Method" step 4 and "Parser edge cases".
