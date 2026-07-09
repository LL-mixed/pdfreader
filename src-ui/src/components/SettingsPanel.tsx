import { useState } from "react";
import type { Theme } from "../lib/types";
import { isValidColor } from "../lib/color";

export interface SettingsPanelProps {
  theme: Theme;
  background: string;
  foreground: string | null;
  fontFamily: string | null;
  pdfFontFamily: string | null;
  uiFontScale: number;
  /** Curated system font families from `list_fonts` (design.md:243). */
  fonts: string[];
  /** Recently-used families, surfaced in a dedicated optgroup. */
  recentFonts: string[];
  onThemeChange: (theme: Theme) => void;
  onBackgroundChange: (background: string) => void;
  onForegroundChange: (foreground: string | null) => void;
  onFontFamilyChange: (fontFamily: string | null) => void;
  onPdfFontFamilyChange: (pdfFontFamily: string | null) => void;
  onUiFontScaleChange: (scale: number) => void;
}

const OTHER_SENTINEL = "__other__";

export function SettingsPanel({
  theme,
  background,
  foreground,
  fontFamily,
  pdfFontFamily,
  uiFontScale,
  fonts,
  recentFonts,
  onThemeChange,
  onBackgroundChange,
  onForegroundChange,
  onFontFamilyChange,
  onPdfFontFamilyChange,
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
      <div className="settings-group">
        <p className="settings-group-label">Appearance</p>
        <div className="settings-theme-row">
          {(["light", "dark", "system"] as const).map((t) => (
            <label key={t} className="settings-theme-option">
              <input
                type="radio"
                name="theme"
                value={t}
                checked={theme === t}
                onChange={() => onThemeChange(t)}
              />
              <span>{t}</span>
            </label>
          ))}
        </div>
      </div>

      <div className="settings-group">
        <label className="settings-row">
          <span className="settings-label">Background</span>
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
          <span className="settings-label">Text color</span>
          <span className="settings-inline">
            <input
              type="color"
              value={foreground && isValidColor(foreground) ? foreground : "#000000"}
              onChange={(e) => {
                const value = e.target.value;
                if (isValidColor(value)) onForegroundChange(value);
              }}
              aria-label="page text color"
            />
            <button
              type="button"
              className="settings-link"
              onClick={() => onForegroundChange(null)}
              title="Reset to default (black)"
            >
              reset
            </button>
          </span>
        </label>
      </div>

      <div className="settings-group">
        <label className="settings-row">
          <span className="settings-label">UI font</span>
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
            className="settings-text-input"
            value={fontFamily ?? ""}
            placeholder="Custom font family"
            onChange={(e) => onFontFamilyChange(e.target.value || null)}
            aria-label="custom ui font"
          />
        )}

        <FontPicker
          label="PDF document font"
          ariaLabel="pdf document font family"
          customAriaLabel="custom pdf document font"
          value={pdfFontFamily}
          fonts={fonts}
          recentFonts={recentFonts}
          onChange={onPdfFontFamilyChange}
        />
        <p className="settings-hint">
          Used as a fallback for PDFs without embedded fonts.
        </p>
      </div>

      <div className="settings-group">
        <label className="settings-row">
          <span className="settings-label">UI font scale</span>
          <span className="settings-inline">
            <input
              type="range"
              min={0.85}
              max={1.3}
              step={0.05}
              value={uiFontScale}
              onChange={(e) => onUiFontScaleChange(parseFloat(e.target.value))}
              aria-label="ui font scale"
            />
            <span className="settings-scale-value">{Math.round(uiFontScale * 100)}%</span>
          </span>
        </label>
      </div>
    </form>
  );
}

/** Reusable font-family picker with a "System default" option, curated and
 *  recent optgroups, plus an "Other…" free-text escape hatch. Drives both the
 *  UI chrome font and the PDF document font pickers. */
function FontPicker({
  label,
  ariaLabel,
  customAriaLabel,
  value,
  fonts,
  recentFonts,
  onChange,
}: {
  label: string;
  ariaLabel: string;
  customAriaLabel: string;
  value: string | null;
  fonts: string[];
  recentFonts: string[];
  onChange: (value: string | null) => void;
}) {
  const inList = value !== null && (fonts.includes(value) || recentFonts.includes(value));
  const [otherMode, setOtherMode] = useState(!inList && value !== null);
  const current = otherMode ? OTHER_SENTINEL : inList ? value : "";
  return (
    <>
      <label className="settings-row">
        {label}
        <select
          value={current ?? ""}
          onChange={(e) => {
            const v = e.target.value;
            if (v === OTHER_SENTINEL) {
              setOtherMode(true);
            } else if (v === "") {
              setOtherMode(false);
              onChange(null);
            } else {
              setOtherMode(false);
              onChange(v);
            }
          }}
          aria-label={ariaLabel}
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
          value={value ?? ""}
          placeholder="Custom font family"
          onChange={(e) => onChange(e.target.value || null)}
          aria-label={customAriaLabel}
        />
      )}
    </>
  );
}
