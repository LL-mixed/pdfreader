# Golden Images

This directory holds reference renderings of `fixtures/pdfs/generated/` PDFs.
They are used by the perceptual-hash comparator in
`crates/pdfreader-testkit/src/golden.rs` to validate that page rendering stays
visually stable across code changes and platforms.

## Generating samples

Set `PDFIUM_DYNAMIC_LIB_PATH` and run the xtask golden generator test:

```bash
PDFIUM_DYNAMIC_LIB_PATH=$(cargo xtask fetch-pdfium | cut -d= -f2) \
  cargo test -p xtask generate_golden_sample_if_pdfium_available -- --nocapture
```

## Comparator

- Resize both images to 32x32 and convert to grayscale.
- Compute a difference hash (dHash) from adjacent column comparisons.
- Allow a small Hamming distance threshold for cross-platform variance.
- Reject dimension mismatches outright.

Golden samples should be committed when the rendering pipeline changes in a
visually significant way; routine anti-aliasing or font hinting differences
should stay within the threshold.
