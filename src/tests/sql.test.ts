import { expect, test } from "vitest";
import type { Entity, Kind } from "../api";
import { literal, quoteName, toSql, toUpdate } from "../sql";

const column = (name: string, kind: Kind) => ({ name, kind, id: name === "id", editable: true });
const entity: Entity = {
  name: "Order",
  original: "Order",
  empty: false,
  locked: null,
  fixed: false,
  columns: [column("id", "number"), column("name", "text"), column("paid", "bool"), column("at", "date")],
};
const all = entity.columns.map((c) => c.name);

test("quotes only where SQL needs it", () => {
  expect(["name", "Order", "a b", 'x"y', "1st"].map(quoteName)).toEqual(["name", '"Order"', '"a b"', '"x""y"', '"1st"']);
});

test("writes the view as a query", () => {
  expect(toSql(entity, all, [], null)).toBe('SELECT *\nFROM "Order"');
  const filters = [
    { column: "name", operator: "contains", value: "it's 5%" },
    { column: "paid", operator: "equals", value: "true" },
    { column: "at", operator: "greater", value: "1750000000000" },
    { column: "name", operator: "is_not_null", value: "" },
  ] as const;
  expect(toSql(entity, ["at", "id"], [...filters], { column: "at", descending: true })).toBe(
    `SELECT at, id
FROM "Order"
WHERE name LIKE '%it''s 5\\%%' ESCAPE '\\'
  AND paid = 1
  AND at > 1750000000000
  AND name IS NOT NULL
ORDER BY at DESC`,
  );
});

test("writes values as SQL", () => {
  const write = (kind: Kind, value: string | null) => literal(column("x", kind), value);
  expect(write("text", null)).toBe("NULL");
  expect(write("text", "it's\nfine")).toBe("'it''s\nfine'");
  expect(write("text", "")).toBe("''");
  expect(write("text", "a\r\nb\0")).toBe("'a' || char(13) || '\nb' || char(0)");
  expect(write("bytes", "0a FF")).toBe("x'0aFF'");
  expect(write("bool", "true")).toBe("true");
  expect(write("number", "9007199254740993")).toBe("9007199254740993");
  // Larger than SQL's integers. It reads the sign as part of the number.
  expect(write("number", "18446744073709551615")).toBe("-1");
  expect(write("number", "0.5")).toBe("0.5");
  expect(write("number", "NaN")).toBe("NULL");
});

test("writes an UPDATE to start from", () => {
  const [, name, paid] = entity.columns;
  const { sql, cursor } = toUpdate(entity, name, "An", ["3"]);
  expect(sql).toBe(`UPDATE "Order"\nSET name = 'An'\nWHERE id = 3`);
  expect(sql.slice(0, cursor)).toBe(`UPDATE "Order"\nSET name = 'An`);
  const many = toUpdate(entity, paid, "true", ["3", "4"], "note");
  expect(many.sql).toBe('UPDATE "Order"\nSET paid = true -- note\nWHERE id IN (3, 4)');
  expect(many.sql.slice(many.cursor)).toMatch(/^ -- note/);
});
