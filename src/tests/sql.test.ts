import { expect, test } from "vitest";
import type { Entity, Kind } from "../api";
import { quoteName, toSql } from "../sql";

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
