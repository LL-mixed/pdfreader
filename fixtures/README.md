# PDF Reader Test Fixtures

This directory contains test fixtures used for automated verification of PDF reading capabilities.

## Directory Structure

| Directory | Purpose |
|-----------|---------|
| `pdfs/generated/` | Project-generated PDFs using Rust test utilities |
| `pdfs/third-party/` | Third-party public PDF samples |
| `expected/` | Expected JSON output (outline, links, text, geometry, settings) |
| `golden/` | Render golden images; cross-platform pixel threshold tolerance allowed |

## Fixture Rules

- All third-party PDFs must include a `SOURCE.md` with origin URL, license, download date, and SHA256.
- Single files exceeding 5 MB require a documented justification.
- CI must never download un-locked fixtures from the network. Use `cargo xtask fetch-fixtures` with locked URL + SHA256.

## Expected JSON (`expected/`)

The JSON files under `expected/` (outline, links, text, geometry, settings) are
**format references** that document the canonical shape emitted by the CLI and
the IPC commands. Each file wraps an illustrative example under a `sample` key
(alongside a human-readable `comment`). They pair with the deterministic PDFs
produced on-the-fly by `pdfreader-testkit`; live behavioural assertions live
inline in the crate test suites, while these files stabilise the wire format
and feed `cargo xtask verify-fixtures`.

