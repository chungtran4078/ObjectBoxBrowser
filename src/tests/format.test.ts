import { expect, test } from "vitest";
import { bytes, cellDate, dateParts, digits, duration, isWhole, shortPath } from "../format";

test("dates keep milliseconds and nanoseconds", () => {
  expect(dateParts(1_750_000_000_123, true)).toEqual(["2025-06-15", "15:06:40.123"]);
  expect(dateParts(-1, true)).toEqual(["1969-12-31", "23:59:59.999"]);
  expect(dateParts(9e15, true)).toBeNull();
  expect(cellDate("datenano", { num: "1750000000123456789" }, true)).toEqual(["2025-06-15", "15:06:40.123456789"]);
  expect(cellDate("datenano", -1, true)).toEqual(["1969-12-31", "23:59:59.999999999"]);
  expect(cellDate("date", null, true)).toBeNull();
  for (const other of ["text", 1.5, { num: "NaN" }]) expect(cellDate("datenano", other, true)).toBeNull();
});

test("local time matches the clock of the computer", () => {
  const now = new Date(2024, 1, 29, 13, 5, 9);
  expect(dateParts(now.getTime(), false)).toEqual(["2024-02-29", "13:05:09"]);
});

test("sizes and durations", () => {
  expect([bytes(303), bytes(1500), bytes(690_000_000), bytes(999_999)]).toEqual(["303 B", "1.5 KB", "690 MB", "1.0 MB"]);
  expect([duration(0.31), duration(41), duration(1234), duration(61_000)]).toEqual(["0.3 ms", "41 ms", "1.2 s", "1 min 1 s"]);
});

test("paths lead with what tells files apart", () => {
  expect(shortPath("/Users/a/case-1/objectbox/data.mdb")).toBe("case-1/objectbox");
  expect(shortPath("/Users/a/dumps/data.mdb")).toBe("dumps");
  expect(shortPath("C:\\dumps\\kiosk\\data.mdb")).toBe("kiosk");
  expect(shortPath("/a/copy of data.mdb")).toBe("copy of data.mdb");
  expect(shortPath("/data.mdb")).toBe("data.mdb");
});

test("knows which values are cut off", () => {
  expect([null, 5, "text", { num: "9" }, { hex: "00ff", size: 2 }].every(isWhole)).toBe(true);
  expect([{ hex: "00", size: 2 }, { text: "a", size: 900 }, { items: 3, size: 90 }].some(isWhole)).toBe(false);
  expect(digits({ num: "18446744073709551615" })).toBe("18446744073709551615");
});
