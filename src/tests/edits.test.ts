import { expect, test } from "vitest";
import type { Column, Kind, Opened } from "../api";
import { type Edits, find, fromInput, insert, remove, setValue, tally, toCell, toInput, toRequest } from "../edits";

const column = (kind: Kind, name = "x"): Column => ({ name, kind, id: false, editable: true });
const one = { entity: "Person", id: "7" };

test("setting a field and setting it back", () => {
  let edits: Edits = setValue([], one, "name", "B", "A");
  edits = setValue(edits, one, "age", null, "3");
  expect(edits).toMatchObject([{ action: "update", id: "7", set: { name: "B", age: null } }]);
  edits = setValue(edits, one, "name", "A", "A");
  expect(find(edits, one)?.set).toEqual({ age: null });
  expect(setValue(edits, one, "age", "3", "3")).toEqual([]);
});

test("NULL and an empty text differ", () => {
  expect(setValue([], one, "name", "", null)).toHaveLength(1);
  expect(setValue([], one, "name", null, "")).toHaveLength(1);
  expect(setValue([], one, "name", null, null)).toHaveLength(0);
});

test("deleting drops other changes and spares other entities", () => {
  let edits = setValue([], one, "name", "B", "A");
  edits = setValue(edits, { entity: "Team", id: "7" }, "name", "B", "A");
  edits = insert(edits, "Person", ["7"]).edits;
  edits = remove(edits, "Person", ["7", "8"]);
  expect(tally(edits)).toEqual({ updated: 1, added: 1, deleted: 2 });
  expect(find(edits, one)?.action).toBe("delete");
  // Once more changes nothing.
  expect(tally(remove(edits, "Person", ["7"]))).toEqual(tally(edits));
});

test("new records keep an empty set of fields", () => {
  const { edits, keys } = insert([], "Person", null);
  const filled = setValue(edits, { key: keys[0] }, "name", "N");
  expect(filled[0]).toMatchObject({ action: "insert", id: null, set: { name: "N" } });
  expect(setValue(filled, { key: keys[0] }, "name", "", "")[0].set).toEqual({});
});

test("requests use positions, and say when something is gone", () => {
  const file = { entities: [{ name: "Team", columns: [] }, { name: "Person", columns: [column("text", "name")] }] };
  const edits = setValue(setValue([], one, "name", "B"), one, "lost", "C");
  expect(toRequest(edits, file as unknown as Opened)[0]).toMatchObject({
    entity: 1, id: "7", set: [[0, "B"], [0xffffffff, "C"]],
  });
  expect(toRequest(setValue([], { entity: "Gone", id: "1" }, "a", "b"), file as unknown as Opened)[0].entity).toBe(0xffffffff);
});

test("values survive editing", () => {
  const day = column("date");
  const nano = column("datenano");
  for (const utc of [true, false]) {
    for (const ms of ["1750000000123", "0", "-1", "951782400000"]) {
      expect(fromInput(day, toInput(day, { num: ms }, utc) ?? "", utc)).toBe(ms);
    }
    const ns = "1750000000123456789";
    expect(fromInput(nano, toInput(nano, { num: ns }, utc) ?? "", utc)).toBe(ns);
  }
  expect(toInput(column("bytes"), { hex: "0aff", size: 2 }, true)).toBe("0a ff");
  expect(toCell(column("bytes"), "0A ff")).toEqual({ hex: "0aff", size: 2 });
  expect(toInput(column("number"), { num: "9007199254740993" }, true)).toBe("9007199254740993");
});

test("dates are checked", () => {
  const day = column("date");
  expect(fromInput(day, "2025-06-15", true)).toBe("1749945600000");
  expect(fromInput(day, "2025-06-15 15:06", true)).toBe("1749999960000");
  for (const text of ["2025-02-31", "2025-13-01", "2025-06-15 25:00", "2025-06-15 10:60", "tomorrow", ""]) {
    expect(fromInput(day, text, true), text).toBeNull();
  }
});
