import { expect, test } from "vitest";
import { contains, parse, print } from "../json";
import { recordJson } from "../Record";

test("round trip keeps digits, order and text", () => {
  const text = '{"b":12345678901234567890.10,"a":[1,-2e5,true,null,{}],"t":"x \\" {y}, [z]: \\\\","ệ":[]}';
  const node = parse(text);
  expect(node && print(node).replace(/\n\s*/g, "").replace(/": /g, '":')).toBe(text);
  expect(print(parse('{"a":[1]}')!)).toBe('{\n  "a": [\n    1\n  ]\n}');
});

test("rejects everything else", () => {
  for (const text of ["", "12", '"a"', "{a:1}", "[1,]", "{} x", "[".repeat(2000) + "]".repeat(2000)]) {
    expect(parse(text)).toBeNull();
  }
});

test("finds keys and values", () => {
  const node = parse('{"Order":[{"code":"ABC"}]}')!;
  expect([contains(node, "order"), contains(node, "abc"), contains(node, "xyz")]).toEqual([true, true, false]);
});

test("records become valid JSON", () => {
  const columns = ["id", "json", "text", "raw", "none", "nan"].map((name) => ({ name, kind: null, id: false, editable: false }));
  const text = recordJson(columns, [{ num: "9007199254740993" }, '{"a": 1.50}', "{broken", { hex: "00ff", size: 2 }, null, { num: "NaN" }]);
  expect(text).toContain('"id": 9007199254740993');
  expect(text).toContain('"a": 1.50');
  expect(JSON.parse(text)).toMatchObject({ text: "{broken", raw: "00ff", none: null, nan: null });
});
