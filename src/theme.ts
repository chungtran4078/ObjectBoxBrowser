import { setWindowTheme } from "./platform";

export type Theme = "system" | "light" | "dark";
export const THEMES: Theme[] = ["system", "light", "dark"];
export const isTheme = (value: unknown): value is Theme => THEMES.includes(value as Theme);

const systemDark = matchMedia("(prefers-color-scheme: dark)");
let chosen: Theme = "system";

const draw = () => {
  const dark = chosen === "dark" || (chosen === "system" && systemDark.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
};
systemDark.addEventListener("change", draw);
draw();

export async function setTheme(theme: Theme) {
  chosen = theme;
  draw();
  // The frame of the window and the dialogs of the system.
  await setWindowTheme(theme === "system" ? null : theme);
}
