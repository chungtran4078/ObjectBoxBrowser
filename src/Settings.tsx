import { Flag } from "./Flag";
import { CODES, LANGUAGES, type Language, language, t } from "./i18n";
import { Icon } from "./icons";
import { modifier } from "./platform";
import { Select } from "./Select";
import { type Theme, THEMES } from "./theme";
import { Choice, IconButton, Popover } from "./ui";

/** Sits in the top right corner of every screen. */
export const SettingsButton = (props: { onClick: (at: HTMLElement) => void }) => (
  <span className="settings-button">
    <IconButton icon="gear" title={`${t.settings} (${modifier},)`} onClick={props.onClick} />
  </span>
);

/** The place where the settings open, also without a click on the button. */
export const settingsPlace = () => document.querySelector<HTMLElement>(".settings-button button");

export function Settings(props: {
  at: HTMLElement;
  theme: Theme;
  onTheme: (theme: Theme) => void;
  onLanguage: (language: Language) => void;
  /** Whether the app looks for a new version on its own. */
  updates: boolean;
  onUpdates: (on: boolean) => void;
  onShow: (dialog: "library" | "backups") => void;
  onClose: () => void;
}) {
  return (
    <Popover at={props.at} label={t.settings} onClose={props.onClose}>
      <div className="form settings">
        <span className="dim">{t.language}</span>
        <Select
          label={t.language}
          value={language}
          options={CODES.map((code) => ({ value: code, text: LANGUAGES[code].name, icon: <Flag language={code} /> }))}
          onChange={props.onLanguage}
        />
        <span className="dim">{t.appearance}</span>
        <Choice
          label={t.appearance}
          value={props.theme}
          options={THEMES.map((theme) => [theme, t.themes[theme]])}
          onChange={props.onTheme}
        />
      </div>
      <label title={t.checkDailyHint}>
        <input type="checkbox" checked={props.updates} onChange={(e) => props.onUpdates(e.target.checked)} />
        {t.checkDaily}
      </label>
      <hr />
      <button type="button" onClick={() => props.onShow("backups")}>
        <Icon name="clock" />
        {t.backups}
      </button>
      <button type="button" onClick={() => props.onShow("library")}>
        <Icon name="box" />
        {t.library}
      </button>
    </Popover>
  );
}
