import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SettingsPanel } from "./SettingsPanel";

describe("SettingsPanel", () => {
  it("calls onThemeChange when a theme is selected", () => {
    const onThemeChange = vi.fn();
    render(
      <SettingsPanel
        theme="light"
        background="#FFFFFF"
        fontFamily={null}
        uiFontScale={1}
        onThemeChange={onThemeChange}
        onBackgroundChange={vi.fn()}
        onFontFamilyChange={vi.fn()}
        onUiFontScaleChange={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByLabelText("dark"));
    expect(onThemeChange).toHaveBeenCalledWith("dark");
  });

  it("calls onBackgroundChange when color changes", () => {
    const onBackgroundChange = vi.fn();
    render(
      <SettingsPanel
        theme="light"
        background="#FFFFFF"
        fontFamily={null}
        uiFontScale={1}
        onThemeChange={vi.fn()}
        onBackgroundChange={onBackgroundChange}
        onFontFamilyChange={vi.fn()}
        onUiFontScaleChange={vi.fn()}
      />,
    );

    const color = screen.getByLabelText("page background");
    fireEvent.change(color, { target: { value: "#101010" } });
    expect(onBackgroundChange).toHaveBeenCalledWith("#101010");
  });
});
