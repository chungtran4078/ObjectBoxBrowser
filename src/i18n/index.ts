import { createContext } from "react";
import { en, type Texts } from "./en";
import { ja } from "./ja";
import { setLocale } from "./number";
import { ru } from "./ru";
import { vi } from "./vi";
import { zh } from "./zh";

export type { Texts };
export type Language = "en" | "vi" | "zh" | "ru" | "ja";

/** Each language with its own name for itself. */
export const LANGUAGES: Record<Language, { name: string; locale: string; texts: Texts }> = {
  en: { name: "English", locale: "en-US", texts: en },
  vi: { name: "Tiếng Việt", locale: "vi-VN", texts: vi },
  zh: { name: "简体中文", locale: "zh-CN", texts: zh },
  ru: { name: "Русский", locale: "ru-RU", texts: ru },
  ja: { name: "日本語", locale: "ja-JP", texts: ja },
};
export const CODES = Object.keys(LANGUAGES) as Language[];
export const isLanguage = (code: unknown): code is Language => CODES.includes(code as Language);

/** The texts of the current language. Read it while drawing and do not keep it. */
export let t: Texts = en;
export let language: Language = "en";

/** Views that skip drawing when their input is the same use this to notice a new language. */
export const LanguageContext = createContext<Language>("en");

export function setLanguage(next: Language) {
  const { locale, texts } = LANGUAGES[next];
  language = next;
  t = texts;
  setLocale(locale);
  // Chinese and Japanese share characters that are drawn differently.
  if (typeof document !== "undefined") document.documentElement.lang = locale;
}

/** The first language of the system that the app knows, or English. */
export function matching(system: readonly string[]): Language {
  for (const code of system) {
    const found = code.toLowerCase().split(/[-_]/)[0];
    if (isLanguage(found)) return found;
  }
  return "en";
}
