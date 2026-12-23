import { afterEach, expect, test } from "vitest";
import { bytes, duration } from "../format";
import { CODES, LANGUAGES, matching, setLanguage, t } from "../i18n";
import { ERRORS, translateError } from "../i18n/errors";

afterEach(() => setLanguage("en"));

/** Functions are called, so that their texts are compared too. */
function flatten(value: unknown, path = ""): [string, string][] {
  if (typeof value === "function") {
    const args = Array.from({ length: value.length }, (_, i) => 1234 + i);
    // Some functions change the case of a text.
    try {
      return [[path, value(...args)]];
    } catch {
      return [[path, value(1234, "Now", true)]];
    }
  }
  if (typeof value === "string") return [[path, value]];
  return Object.entries(value as object).flatMap(([key, item]) => flatten(item, `${path}/${key}`));
}

test("no language has empty or forgotten texts", () => {
  const english = new Map(flatten(LANGUAGES.en.texts));
  for (const code of CODES) {
    setLanguage(code);
    const texts = flatten(t);
    expect(texts.length).toBe(english.size);
    for (const [path, text] of texts) {
      expect(text, `${code}${path}`).not.toBe("");
      expect(text, `${code}${path}`).not.toMatch(/undefined|NaN|\[object/);
    }
    if (code === "en" || code === "vi") continue;
    // In these scripts, a text of plain English words was forgotten.
    const forgotten = texts.filter(
      ([path, text]) => !path.startsWith("/units") && !/[\u0400-\u04ff\u3040-\u30ff\u4e00-\u9fff]/.test(text),
    );
    expect(forgotten.map(([path]) => path).filter((path) => !["/part", "/inUtc"].includes(path)), code).toEqual([]);
  }
});

test("Russian words follow the number", () => {
  setLanguage("ru");
  expect([1, 2, 5, 11, 21, 104].map((n) => t.rows(n))).toEqual([
    "1 строка", "2 строки", "5 строк", "11 строк", "21 строка", "104 строки",
  ]);
  expect(t.exportRows(1)).toBe("Экспортировать 1 строку");
});

test("numbers and units follow the language", () => {
  setLanguage("vi");
  expect([t.rows(700_000), bytes(1500), duration(1234)]).toEqual(["700.000 dòng", "1,5 KB", "1,2 giây"]);
  setLanguage("ru");
  expect(bytes(1500)).toBe("1,5 КБ");
});

test("the language of the system is recognized", () => {
  expect(["vi-VN", "zh-Hans-CN", "ru_RU", "ja", "en-GB", "de-DE"].map((code) => matching([code]))).toEqual([
    "vi", "zh", "ru", "ja", "en", "en",
  ]);
  expect(matching(["fr-FR", "ja-JP"])).toBe("ja");
});

test("errors are translated and keep their values", () => {
  setLanguage("vi");
  expect(translateError("/a/b.mdb was not found.")).toBe("Không tìm thấy /a/b.mdb.");
  expect(translateError("Invoice: the database is damaged: page size")).toBe("Invoice: Database bị hỏng: page size");
  expect(translateError("no such column: nope")).toBe("no such column: nope");
  expect(translateError("Enter a whole number from -128 to 127.")).toBe("Hãy nhập số nguyên từ -128 đến 127.");
  expect(translateError("Enter a list such as [1, 2].")).toBe("Hãy nhập danh sách, ví dụ [1, 2].");
  expect(translateError("Person.email must be unique, and another record has this value.")).toBe(
    "Person.email phải là duy nhất, nhưng một bản ghi khác đã có giá trị này.",
  );
  setLanguage("en");
  expect(translateError("This file is closed.")).toBe("This file is closed.");
});

test("every message of the Rust side has a translation", () => {
  const files = import.meta.glob("../../crates/*/src/*.rs", { query: "?raw", import: "default", eager: true });
  // Mistakes of the interface and details for developers, which users do not get to see.
  const internal = ["Cancelled", "This is not an ID.", "Not possible.", "There is no such history.", "made by a newer version", "{message}"];
  const found = new Set<string>();
  for (const source of Object.values(files) as string[]) {
    const code = source.split("#[cfg(test)]")[0];
    for (const pattern of [
      /\bError::new\(\s*(?:format!\(\s*)?"((?:[^"\\]|\\.)*)"/g,
      /#\[error\("((?:[^"\\]|\\.)*)"\)\]/g,
      /(?:let message =|=>) format!\(\s*"((?:[^"\\]|\\.)*)"/g,
    ]) {
      for (const [, text] of code.matchAll(pattern)) found.add(text.replaceAll('\\"', '"').replace(/\{\w*\}/g, "{}"));
    }
  }
  expect(found.size).toBeGreaterThan(20);
  const missing = [...found].filter((text) => !Object.hasOwn(ERRORS, text) && !internal.includes(text));
  // `{name}: {reason}` is handled in code.
  expect(missing.filter((text) => text !== "{}: {}" && text !== "{}")).toEqual([]);
});
