# CycloneDX 1.6 JSON schema (vendored copy)

Used to validate the SBOM-style list of a release evidence pack (`EP-11-sbom.cdx.json`,
PRD FR-068; `crates/lp-pack/DESIGN_NOTES.md` PK-08; ADR-0040). Test-time only: LogicProof
never fetches a schema at runtime.

| File | Source (accessed 2026-12-16) | SHA-256 |
|---|---|---|
| `bom-1.6.schema.json` | https://raw.githubusercontent.com/CycloneDX/specification/1.6/schema/bom-1.6.schema.json | `3e92dddbc30cf7f6a02b80f0942b1a4cfd4fb1c26f1dfc4310afa9d613cafb93` |
| `spdx.schema.json` | https://raw.githubusercontent.com/CycloneDX/specification/1.6/schema/spdx.schema.json | `baa9d3bd1ed57b6751b0887edead6b5063ff53ff7429cf85d476c6c94af0166e` |
| `jsf-0.82.schema.json` | https://raw.githubusercontent.com/CycloneDX/specification/1.6/schema/jsf-0.82.schema.json | `8bae002c25e723db7ee1f26afde680ae1a2b1a8f6b4b4b0fd65dc3becb090aae` |

Schema id: `http://cyclonedx.org/schema/bom-1.6.schema.json` (JSON Schema draft-07).
Licence: Apache License 2.0, as stated in the schema's `$comment` ("CycloneDX JSON schema is
published under the terms of the Apache License 2.0."). The files are unmodified.

The `lp-pack` test `sbom_validates_against_cyclonedx_1_6` validates a generated list with
Python `jsonschema` (Draft 7 validator, local registry for the two referenced schemas) when
`python3` with `jsonschema` is installed, and reports that it skipped otherwise.
