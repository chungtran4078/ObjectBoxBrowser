// Changes that the user made but did not write to the file yet.
import type { Cell, Column, Opened } from "./api";
import { cellDate, dateParts, digits } from "./format";

export interface Change {
  key: string;
  /** Names instead of positions, because these can differ after the file is loaded again. */
  entity: string;
  action: "insert" | "update" | "delete";
  /** For new records only if the user chose one. */
  id: string | null;
  /** The record that a new one is a copy of. */
  from?: string;
  /** New values by column, in the form that crates/obx-app/src/input.rs reads. */
  set: Record<string, string | null>;
}

export type Edits = Change[];

/** As in crates/obx-app/src/edit.rs. */
export const MAX_CHANGES = 10_000;

/** A stored record, or the key of a new one. */
export type Target = { entity: string; id: string } | { key: string };

let keys = 0;
const newKey = () => `c${++keys}`;

export function find(edits: Edits, target: Target): Change | undefined {
  return "key" in target
    ? edits.find((c) => c.key === target.key)
    : edits.find((c) => c.entity === target.entity && c.action !== "insert" && c.id === target.id);
}

const replace = (edits: Edits, change: Change) => edits.map((c) => (c.key === change.key ? change : c));

/** Sets a field. A value equal to `original` takes the change back. */
export function setValue(edits: Edits, target: Target, column: string, value: string | null, original?: string | null): Edits {
  const old = find(edits, target);
  const { [column]: _, ...others } = old?.set ?? {};
  const set = value === original ? others : { ...others, [column]: value };
  if (old?.action === "insert") return replace(edits, { ...old, set });
  if (!Object.keys(set).length) return edits.filter((c) => c !== old);
  if (old) return replace(edits, { ...old, action: "update", set });
  if ("key" in target) return edits;
  return [...edits, { key: newKey(), entity: target.entity, action: "update", id: target.id, set }];
}

/** Marks records as deleted. Other changes to them are dropped. */
export function remove(edits: Edits, entity: string, ids: string[]): Edits {
  const gone = new Set(ids);
  const others = edits.filter((c) => c.entity !== entity || c.action === "insert" || !gone.has(c.id ?? ""));
  return [...others, ...ids.map((id): Change => ({ key: newKey(), entity, action: "delete", id, set: {} }))];
}

export function insert(edits: Edits, entity: string, from: string[] | null): { edits: Edits; keys: string[] } {
  const added = (from ?? [undefined]).map(
    (from): Change => ({ key: newKey(), entity, action: "insert", id: null, ...(from && { from }), set: {} }),
  );
  return { edits: [...edits, ...added], keys: added.map((c) => c.key) };
}

export const drop = (edits: Edits, key: string): Edits => edits.filter((c) => c.key !== key);

export const tally = (edits: Edits) => ({
  updated: edits.filter((c) => c.action === "update").length,
  added: edits.filter((c) => c.action === "insert").length,
  deleted: edits.filter((c) => c.action === "delete").length,
});

/** For entities and columns that are gone. The Rust side then says so. */
const NOWHERE = 0xffffffff;

export function toRequest(edits: Edits, file: Opened) {
  return edits.map(({ set, entity: name, ...change }) => {
    const entity = file.entities.findIndex((e) => e.name === name);
    const at = (column: string) => file.entities[entity]?.columns.findIndex((c) => c.name === column) ?? -1;
    const position = (index: number) => (index < 0 ? NOWHERE : index);
    return {
      ...change,
      entity: position(entity),
      set: Object.entries(set).map(([column, value]) => [position(at(column)), value]),
    };
  });
}

/** A new value as the grid and the record show it. */
export function toCell(column: Pick<Column, "kind">, value: string | null): Cell {
  if (value === null) return null;
  const text = value.trim();
  switch (column.kind) {
    case "bool":
      return text === "true" || text === "1";
    case "number":
    case "date":
    case "datenano":
      return { num: text };
    case "bytes": {
      const hex = text.replace(/\s/g, "").toLowerCase();
      return { hex, size: hex.length / 2 };
    }
    default:
      return value;
  }
}

/** The complete value of a field in the form of `Change.set`. */
export const stored = (column: Column, cell: Cell): string | null =>
  cell !== null && (column.kind === "date" || column.kind === "datenano") ? digits(cell) : toInput(column, cell, true);

/** The complete value of a field as the user edits it. */
export function toInput(column: Column, cell: Cell, utc: boolean): string | null {
  if (cell === null) return null;
  if (typeof cell === "object" && "hex" in cell) return cell.hex.match(/../g)?.join(" ") ?? "";
  const date = cellDate(column.kind, cell, utc);
  return date ? date.join(" ") : typeof cell === "string" ? cell : digits(cell);
}

const DATE = /^(\d{4})-(\d\d)-(\d\d)(?:[ T](\d\d):(\d\d)(?::(\d\d)(?:[.,](\d{1,9}))?)?)?$/;

/** What the user typed in the form that is stored. Null if it is not a date. */
export function fromInput(column: Column, text: string, utc: boolean): string | null {
  if (column.kind !== "date" && column.kind !== "datenano") return text;
  const typed = text.trim();
  if (/^-?\d+$/.test(typed)) return typed;
  const parts = DATE.exec(typed);
  if (!parts) return null;
  const [year, month, day, hour, minute, second] = parts.slice(1, 7).map((part) => Number(part ?? 0));
  const date = new Date(0);
  if (utc) {
    date.setUTCFullYear(year, month - 1, day);
    date.setUTCHours(hour, minute, second);
  } else {
    date.setFullYear(year, month - 1, day);
    date.setHours(hour, minute, second);
  }
  // Rejects the 31st of February, which JavaScript turns into a day in March.
  const same = dateParts(date.getTime(), utc);
  if (same?.[0] !== `${parts[1]}-${parts[2]}-${parts[3]}` || hour > 23 || minute > 59 || second > 59) return null;
  const fraction = (parts[7] ?? "").padEnd(9, "0");
  return column.kind === "date"
    ? String(date.getTime() + Number(fraction.slice(0, 3)))
    : String(BigInt(date.getTime()) * 1_000_000n + BigInt(fraction));
}
