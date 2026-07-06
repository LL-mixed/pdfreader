import type { Theme } from "../lib/types";

export interface SettingsPanelProps {
  theme: Theme;
  background: string;
  fontFamily: string | null;
  uiFontScale: number;
  onThemeChange: (theme: Theme) => void;
  onBackgroundChange: (background: string) => void;
  onFontFamilyChange: (fontFamily: string | null) => void;
  onUiFontScaleChange: (scale: number) => void;
}

export function SettingsPanel({
  theme,
  background,
  fontFamily,
  uiFontScale,
  onThemeChange,
  onBackgroundChange,
  onFontFamilyChange,
  onUiFontScaleChange,
}: SettingsPanelProps) {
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
          value={background}
          onChange={(e) => onBackgroundChange(e.target.value)}
          aria-label="page background"
        />
      </label>

      <label className="settings-row">
        UI font
        <input
          type="text"
          value={fontFamily ?? ""}
          placeholder="System font"
          onChange={(e) => onFontFamilyChange(e.target.value || null)}
          aria-label="ui font family"
        />
      </label>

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
