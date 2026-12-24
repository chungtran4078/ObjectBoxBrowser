import { expect, test } from "vitest";
import type { Column, Kind, Opened } from "../api";
import {
  addUpdates,
  type Edits,
  find,
  fromInput,
  hasMixedLines,
  insert,
  keepLineEndings,
  markOutdated,
  remove,
  setValue,
  tally,
  toCell,
  toInput,
  toRequest,
} from "../edits";

declare const process: { env: Record<string, string | undefined> };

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

test("changes to records that are different now are marked", () => {
  let edits = setValue([], one, "name", "B", "A");
  edits = setValue(edits, { ...one, id: "8" }, "name", "B", "A");
  const sent = insert(edits, "Person", null).edits;
  const later = remove(sent, "Person", ["9"]);
  const marked = markOutdated(later, sent, [sent[0].key]);
  expect(marked.map((c) => !!c.outdated)).toEqual([true, false, false, true]);
});

test("line endings are kept", () => {
  expect(keepLineEndings("a\nb!\n", "a\r\nb\r\n")).toBe("a\r\nb!\r\n");
  expect(keepLineEndings("a\nb", "a\nb\n")).toBe("a\nb");
  expect(keepLineEndings("a\nb", null)).toBe("a\nb");
  expect(["a\r\nb", "a\nb", "a\r\nb\nc", "a\rb", null].map(hasMixedLines)).toEqual([false, false, true, true, false]);
});

test("times around a change of the clock", () => {
  const zone = process.env.TZ;
  process.env.TZ = "Europe/Berlin";
  try {
    const day = column("date");
    // Skipped in spring.
    expect(fromInput(day, "2025-03-30 02:30:00", false)).toBeNull();
    expect(fromInput(day, "2025-03-30 03:30:00", false)).toBe("1743298200000");
    // Twice in autumn: the seconds change, not the hour.
    for (const ms of [1761438600000, 1761442200000]) {
      expect(toInput(day, { num: String(ms) }, false)).toBe("2025-10-26 02:30:00");
      expect(fromInput(day, "2025-10-26 02:30:05", false, String(ms))).toBe(String(ms + 5000));
    }
  } finally {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  }
});

test("an UPDATE joins the changes made by hand", () => {
  const columns = [column("text", "name"), column("number", "age")];
  const file = { entities: [{ name: "Person", columns }] } as unknown as Opened;
  let edits = setValue([], one, "name", "by hand", "A");
  edits = remove(edits, "Person", ["8"]);
  const next = addUpdates(edits, file, [
    { entity: 0, id: "7", set: [[1, "5", false]] },
    { entity: 0, id: "8", set: [[1, "5", false]] },
    { entity: 0, id: "9", set: [[0, "B", false], [1, "5", true]] },
  ]);
  expect(find(next, one)?.set).toEqual({ name: "by hand", age: "5" });
  // SQL does not know that this one is deleted.
  expect(find(next, { entity: "Person", id: "8" })?.action).toBe("delete");
  expect(find(next, { entity: "Person", id: "9" })?.set).toEqual({ name: "B" });
  // Back to what the file has.
  const back = addUpdates(next, file, [{ entity: 0, id: "9", set: [[0, "A", true]] }]);
  expect(back).toHaveLength(2);
  // Nothing new, so there is nothing to undo.
  expect(addUpdates(next, file, [{ entity: 0, id: "9", set: [[0, "B", false], [1, "5", true]] }])).toBe(next);
});
