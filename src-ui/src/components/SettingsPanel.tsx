import { useState } from "react";
import type { Theme } from "../lib/types";
import { isValidColor } from "../lib/color";

export interface SettingsPanelProps {
  theme: Theme;
  background: string;
  fontFamily: string | null;
  uiFontScale: number;
  /** Curated system font families from `list_fonts` (design.md:243). */
  fonts: string[];
  /** Recently-used families, surfaced in a dedicated optgroup. */
  recentFonts: string[];
  onThemeChange: (theme: Theme) => void;
  onBackgroundChange: (background: string) => void;
  onFontFamilyChange: (fontFamily: string | null) => void;
  onUiFontScaleChange: (scale: number) => void;
}

const OTHER_SENTINEL = "__other__";

export function SettingsPanel({
  theme,
  background,
  fontFamily,
  uiFontScale,
  fonts,
  recentFonts,
  onThemeChange,
  onBackgroundChange,
  onFontFamilyChange,
  onUiFontScaleChange,
}: SettingsPanelProps) {
  const inList =
    fontFamily !== null && (fonts.includes(fontFamily) || recentFonts.includes(fontFamily));
  const [otherMode, setOtherMode] = useState(!inList && fontFamily !== null);

  const current = otherMode
    ? OTHER_SENTINEL
    : inList
      ? fontFamily
      : "";

  return (
    <form className="settings-panel" onSubmit={(e) => e.preventDefault()}>
      <fieldset>
        <legend>Theme</legend>
        {(["light", "dark", "system"] as const).map((t) => (
          <label key={t} className="settings-row">
            <input
              type="radio"
              name="theme"
              value={t}
              checked={theme === t}
              onChange={() => onThemeChange(t)}
            />
            {t}
          </label>
        ))}
      </fieldset>

      <label className="settings-row">
        Background
        <input
          type="color"
          value={isValidColor(background) ? background : "#FFFFFF"}
          onChange={(e) => {
            const value = e.target.value;
            if (isValidColor(value)) onBackgroundChange(value);
          }}
          aria-label="page background"
        />
      </label>

      <label className="settings-row">
        UI font
        <select
          value={current ?? ""}
          onChange={(e) => {
            const v = e.target.value;
            if (v === OTHER_SENTINEL) {
              setOtherMode(true);
            } else if (v === "") {
              setOtherMode(false);
              onFontFamilyChange(null);
            } else {
              setOtherMode(false);
              onFontFamilyChange(v);
            }
          }}
          aria-label="ui font family"
        >
          <option value="">System default</option>
          {recentFonts.length > 0 && (
            <optgroup label="Recent">
              {recentFonts.map((f) => (
                <option key={f} value={f}>
                  {f}
                </option>
              ))}
            </optgroup>
          )}
          <optgroup label="System fonts">
            {fonts.map((f) => (
              <option key={f} value={f}>
                {f}
              </option>
            ))}
          </optgroup>
          <option value={OTHER_SENTINEL}>Other…</option>
        </select>
      </label>
      {otherMode && (
        <input
          type="text"
          className="settings-row"
          value={fontFamily ?? ""}
          placeholder="Custom font family"
          onChange={(e) => onFontFamilyChange(e.target.value || null)}
          aria-label="custom ui font"
        />
      )}

      <label className="settings-row">
        UI font scale
        <input
          type="range"
          min={0.85}
          max={1.3}
          step={0.05}
          value={uiFontScale}
          onChange={(e) => onUiFontScaleChange(parseFloat(e.target.value))}
          aria-label="ui font scale"
        />
        <span>{Math.round(uiFontScale * 100)}%</span>
      </label>
    </form>
  );
}
