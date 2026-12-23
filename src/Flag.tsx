import type { ReactNode } from "react";
import type { Language } from "./i18n";

const FLAGS: Record<Language, ReactNode> = {
  en: (
    <>
      <path fill="#fff" d="M0 0h30v20H0z" />
      <path stroke="#b22234" strokeWidth="1.54" d="M0 0.77h30M0 3.85h30M0 6.92h30M0 10.00h30M0 13.08h30M0 16.15h30M0 19.23h30" />
      <path fill="#3c3b6e" d="M0 0h12.500v10.770H0z" />
      <path stroke="#fff" strokeWidth="1" strokeLinecap="round" d="M1.7 1.9h.01M3.9 1.9h.01M6.1 1.9h.01M8.3 1.9h.01M10.5 1.9h.01M1.7 4.2h.01M3.9 4.2h.01M6.1 4.2h.01M8.3 4.2h.01M10.5 4.2h.01M1.7 6.5h.01M3.9 6.5h.01M6.1 6.5h.01M8.3 6.5h.01M10.5 6.5h.01M1.7 8.8h.01M3.9 8.8h.01M6.1 8.8h.01M8.3 8.8h.01M10.5 8.8h.01" />
    </>
  ),
  vi: (
    <>
      <path fill="#da251d" d="M0 0h30v20H0z" />
      <path fill="#ff0" d="M15.00 4.40L16.35 8.55L20.71 8.55L17.18 11.11L18.53 15.25L15.00 12.69L11.47 15.25L12.82 11.11L9.29 8.55L13.65 8.55z" />
    </>
  ),
  zh: (
    <>
      <path fill="#ee1c25" d="M0 0h30v20H0z" />
      <path fill="#ff0" d="M5.00 2.00L5.67 4.07L7.85 4.07L6.09 5.35L6.76 7.43L5.00 6.15L3.24 7.43L3.91 5.35L2.15 4.07L4.33 4.07zM9.06 2.57L9.58 1.96L9.17 1.28L9.91 1.59L10.43 0.99L10.36 1.78L11.10 2.10L10.32 2.28L10.25 3.07L9.84 2.39zM10.91 4.16L11.63 3.80L11.52 3.01L12.07 3.59L12.79 3.23L12.42 3.94L12.97 4.51L12.19 4.38L11.81 5.08L11.70 4.29zM10.94 6.70L11.74 6.67L11.96 5.90L12.23 6.65L13.03 6.62L12.40 7.12L12.68 7.87L12.02 7.42L11.39 7.91L11.61 7.14zM9.14 8.31L9.89 8.59L10.39 7.97L10.35 8.77L11.10 9.05L10.33 9.26L10.29 10.06L9.85 9.39L9.08 9.60L9.58 8.98z" />
    </>
  ),
  ru: (
    <>
      <path fill="#fff" d="M0 0h30v7H0z" />
      <path fill="#0039a6" d="M0 6.670h30V14H0z" />
      <path fill="#d52b1e" d="M0 13.330h30V20H0z" />
    </>
  ),
  ja: (
    <>
      <path fill="#fff" d="M0 0h30v20H0z" />
      <circle fill="#bc002d" cx="15" cy="10" r="6" />
    </>
  ),
};

/** Drawn here, because Windows has no flags among its emoji. */
export const Flag = ({ language }: { language: Language }) => (
  <span className="flag">
    <svg viewBox="0 0 30 20" aria-hidden="true">
      {FLAGS[language]}
    </svg>
  </span>
);
