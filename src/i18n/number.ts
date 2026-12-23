let locale = "en-US";
let whole = new Intl.NumberFormat(locale);

export function setLocale(next: string) {
  locale = next;
  whole = new Intl.NumberFormat(locale);
}

export const count = (n: number) => whole.format(n);
/** With exactly one digit after the decimal point. */
export const tenths = (n: number) =>
  n.toLocaleString(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
