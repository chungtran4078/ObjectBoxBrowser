// Changes that the user made but did not write to the file yet.
import type { Cell, Column, Opened, Updated } from "./api";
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
  /** The record is different in the file by now than when the user made this change. */
  outdated?: boolean;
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

/**
 * Adds what an UPDATE in SQL changes. SQL only knows the file, so records that are marked as
 * deleted stay deleted.
 */
export function addUpdates(edits: Edits, file: Opened, updated: Updated[]): Edits {
  const place = (entity: string, id: string | null) => `${id}/${entity}`;
  const known = new Map(edits.filter((c) => c.action !== "insert").map((c) => [place(c.entity, c.id), c]));
  const replaced = new Map<Change, Change>();
  const added: Change[] = [];
  for (const one of updated) {
    const entity = file.entities[one.entity];
    const old = known.get(place(entity.name, one.id));
    if (old?.action === "delete") continue;
    const set = { ...old?.set };
    let isNew = false;
    for (const [column, value, same] of one.set) {
      const { name } = entity.columns[column];
      const has = Object.hasOwn(set, name);
      if (same ? !has : has && set[name] === value) continue;
      isNew = true;
      if (same) delete set[name];
      else set[name] = value;
    }
    if (!isNew) continue;
    if (old) replaced.set(old, { ...old, set });
    else added.push({ key: newKey(), entity: entity.name, action: "update", id: one.id, set });
  }
  if (!replaced.size && !added.length) return edits;
  const kept = edits.map((c) => replaced.get(c) ?? c).filter((c) => c.action !== "update" || Object.keys(c.set).length);
  return [...kept, ...added];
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

/**
 * After the file was loaded again: marks changes to records that are different now. `sent` are the
 * changes that were compared. One that was made in the meantime cannot be known, so it is marked.
 */
export const markOutdated = (edits: Edits, sent: Edits, keys: string[]): Edits =>
  edits.map((c) => {
    const isBased = c.action !== "insert" || !!c.from;
    return isBased && (keys.includes(c.key) || !sent.includes(c)) ? { ...c, outdated: true } : c;
  });

/** For entities and columns that are gone. The Rust side then says so. */
const NOWHERE = 0xffffffff;

export function toRequest(edits: Edits, file: Opened) {
  return edits.map(({ set, entity: name, outdated: _, ...change }) => {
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

/** Clocks are changed by half an hour or an hour. */
const SHIFTS = [0, -1_800_000, 1_800_000, -3_600_000, 3_600_000];

/**
 * What the user typed in the form that is stored. Null if it is not a date. `near` is the old
 * value: when the clock is set back, the same time exists twice, and the closer one is meant.
 */
export function fromInput(column: Column, text: string, utc: boolean, near?: string | null): string | null {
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
  // JavaScript turns the 31st of February into a day in March, and moves times that the clock skips.
  const two = (n: number) => String(n).padStart(2, "0");
  const wanted = `${parts[1]}-${parts[2]}-${parts[3]} ${two(hour)}:${two(minute)}:${two(second)}`;
  const fits = (ms: number) => dateParts(ms, utc)?.join(" ") === wanted;
  const times = SHIFTS.map((shift) => date.getTime() + shift).filter(fits);
  if (!times.length) return null;
  const old = near ? Number(column.kind === "date" ? near : BigInt(near) / 1_000_000n) : times[0];
  const time = times.reduce((best, other) => (Math.abs(other - old) < Math.abs(best - old) ? other : best));
  const fraction = (parts[7] ?? "").padEnd(9, "0");
  return column.kind === "date"
    ? String(time + Number(fraction.slice(0, 3)))
    : String(BigInt(time) * 1_000_000n + BigInt(fraction));
}

/** Text fields only know one kind of line ending. This puts back what the old text used. */
export function keepLineEndings(text: string, old: string | null): string {
  const isWindows = !!old?.includes("\r\n") && !/(^|[^\r])\n|\r(?!\n)/.test(old);
  return isWindows ? text.replace(/\r?\n/g, "\r\n") : text;
}

/** Whether a text has line endings that a text field would change for good. */
export const hasMixedLines = (text: string | null) => !!text?.includes("\r") && keepLineEndings(text.replace(/\r\n?/g, "\n"), text) !== text;
