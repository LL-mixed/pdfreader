import { describe, expect, it } from "vitest";
import { formatError } from "./errors";

describe("formatError", () => {
  it("uses the message from Tauri command errors", () => {
    expect(
      formatError({
        kind: "render_failed",
        message: "render failed for page 1: PDFium unavailable",
        reason: "PDFium unavailable",
      }),
    ).toBe("render failed for page 1: PDFium unavailable");
  });

  it("adds recovery suggestions when present", () => {
    expect(
      formatError({
        kind: "file_open",
        message: "cannot open '/missing.pdf': no such file.",
        suggestion: "Pick another PDF.",
      }),
    ).toBe("cannot open '/missing.pdf': no such file. Pick another PDF.");
  });
});
