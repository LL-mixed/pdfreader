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
