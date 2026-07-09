import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SettingsPanel } from "./SettingsPanel";

const FONTS = ["Helvetica", "Arial", "Inter", "system-ui"];

function baseProps(overrides: Partial<React.ComponentProps<typeof SettingsPanel>> = {}) {
  return {
    theme: "light" as const,
    background: "#FFFFFF",
    foreground: null,
    fontFamily: null,
    pdfFontFamily: null,
    uiFontScale: 1,
    fonts: FONTS,
    recentFonts: [],
    onThemeChange: vi.fn(),
    onBackgroundChange: vi.fn(),
    onForegroundChange: vi.fn(),
    onFontFamilyChange: vi.fn(),
    onPdfFontFamilyChange: vi.fn(),
    onUiFontScaleChange: vi.fn(),
    ...overrides,
  };
}

describe("SettingsPanel", () => {
  it("calls onThemeChange when a theme is selected", () => {
    const onThemeChange = vi.fn();
    render(<SettingsPanel {...baseProps({ onThemeChange })} />);

    fireEvent.click(screen.getByLabelText("dark"));
    expect(onThemeChange).toHaveBeenCalledWith("dark");
  });

  it("calls onBackgroundChange when color changes", () => {
    const onBackgroundChange = vi.fn();
    render(<SettingsPanel {...baseProps({ onBackgroundChange })} />);

    const color = screen.getByLabelText("page background");
    fireEvent.change(color, { target: { value: "#101010" } });
    expect(onBackgroundChange).toHaveBeenCalledWith("#101010");
  });

  it("renders a font select populated with system and recent fonts", () => {
    const onFontFamilyChange = vi.fn();
    render(
      <SettingsPanel {...baseProps({ recentFonts: ["Custom Font"], onFontFamilyChange })} />,
    );
    const select = screen.getByLabelText("ui font family") as HTMLSelectElement;
    const options = Array.from(select.options).map((o) => o.value);
    expect(options).toContain("Helvetica");
    expect(options).toContain("Custom Font"); // recent optgroup
    // System default clears the family.
    fireEvent.change(select, { target: { value: "Arial" } });
    expect(onFontFamilyChange).toHaveBeenCalledWith("Arial");
  });

  it("offers an Other text input for arbitrary font names", () => {
    const onFontFamilyChange = vi.fn();
    render(<SettingsPanel {...baseProps({ onFontFamilyChange })} />);
    const select = screen.getByLabelText("ui font family") as HTMLSelectElement;
    fireEvent.change(select, { target: { value: "__other__" } });
    const text = screen.getByLabelText("custom ui font") as HTMLInputElement;
    fireEvent.change(text, { target: { value: "MyOwnFont" } });
    expect(onFontFamilyChange).toHaveBeenCalledWith("MyOwnFont");
  });

  it("exposes a PDF document font picker and reports changes", () => {
    const onPdfFontFamilyChange = vi.fn();
    render(<SettingsPanel {...baseProps({ onPdfFontFamilyChange })} />);
    const select = screen.getByLabelText("pdf document font family") as HTMLSelectElement;
    fireEvent.change(select, { target: { value: "Arial" } });
    expect(onPdfFontFamilyChange).toHaveBeenCalledWith("Arial");
  });

  it("clears the PDF document font when System default is chosen", () => {
    const onPdfFontFamilyChange = vi.fn();
    render(
      <SettingsPanel
        {...baseProps({ pdfFontFamily: "Arial", onPdfFontFamilyChange })}
      />,
    );
    const select = screen.getByLabelText("pdf document font family") as HTMLSelectElement;
    fireEvent.change(select, { target: { value: "" } });
    expect(onPdfFontFamilyChange).toHaveBeenCalledWith(null);
  });
});
