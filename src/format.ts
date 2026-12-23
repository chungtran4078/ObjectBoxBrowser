import type { Cell, Kind } from "./api";
import { t } from "./i18n";
import { count, tenths } from "./i18n/number";

export { count };

export function bytes(n: number): string {
  if (n < 1000) return `${n} ${t.units.b}`;
  let unit = -1;
  while (n >= 999.5) {
    n /= 1000;
    unit++;
  }
  const { kb, mb, gb, tb } = t.units;
  return `${n < 10 ? tenths(n) : Math.round(n)} ${[kb, mb, gb, tb][unit]}`;
}

export function duration(ms: number): string {
  const { units } = t;
  if (ms < 1000) return `${ms < 10 ? tenths(ms) : Math.round(ms)} ${units.ms}`;
  if (ms < 60_000) return `${tenths(ms / 1000)} ${units.s}`;
  return `${Math.floor(ms / 60_000)} ${units.min} ${Math.round((ms % 60_000) / 1000)} ${units.s}`;
}

const two = (n: number) => String(n).padStart(2, "0");

/** Date and time of day. Null outside the range that JavaScript supports. */
export function dateParts(ms: number, utc: boolean): [string, string] | null {
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return null;
  const local = utc ? ms : ms - d.getTimezoneOffset() * 60_000;
  const iso = new Date(local);
  if (Number.isNaN(iso.getTime())) return null;
  const year = iso.getUTCFullYear();
  const day = `${year < 0 || year > 9999 ? year : String(year).padStart(4, "0")}-${two(iso.getUTCMonth() + 1)}-${two(iso.getUTCDate())}`;
  const milliseconds = ((ms % 1000) + 1000) % 1000;
  const time = `${two(iso.getUTCHours())}:${two(iso.getUTCMinutes())}:${two(iso.getUTCSeconds())}`;
  return [day, milliseconds ? `${time}.${String(milliseconds).padStart(3, "0")}` : time];
}

/** The digits of a number, also of one that JavaScript would round. */
export const digits = (cell: Cell): string =>
  cell !== null && typeof cell === "object" && "num" in cell ? cell.num : String(cell);

/** Date and time of a stored value. */
export function cellDate(kind: Kind | null, cell: Cell, utc: boolean): [string, string] | null {
  // Queries can mix other values into a date column.
  if (cell === null || !/^-?\d+$/.test(digits(cell))) return null;
  if (kind === "date") return dateParts(Number(digits(cell)), utc);
  if (kind !== "datenano") return null;
  const nano = BigInt(digits(cell));
  const rest = ((nano % 1_000_000_000n) + 1_000_000_000n) % 1_000_000_000n;
  const parts = dateParts(Number((nano - rest) / 1_000_000n), utc);
  return parts && [parts[0], rest ? `${parts[1]}.${String(rest).padStart(9, "0")}` : parts[1]];
}

/** True if the short form of the grid already is the whole value. */
export function isWhole(cell: Cell): boolean {
  if (cell === null || typeof cell !== "object" || "num" in cell) return true;
  return "hex" in cell && cell.hex.length === cell.size * 2;
}

/** When something happened, in words for recent times. */
export function when(ms: number, now = Date.now()): string {
  const parts = dateParts(ms, false);
  if (!parts) return "";
  const time = parts[1].slice(0, 5);
  if (now - ms < 60_000) return t.justNow;
  if (parts[0] === dateParts(now, false)?.[0]) return t.today(time);
  if (parts[0] === dateParts(now - 86_400_000, false)?.[0]) return t.yesterday(time);
  return `${parts[0]}, ${time}`;
}

const separator = (path: string) => (path.includes("\\") ? "\\" : "/");

export const fileName = (path: string) => path.split(separator(path)).pop() ?? path;

/** Most files are called data.mdb, so the folders around them tell more. */
export function shortPath(path: string): string {
  const split = separator(path);
  const parts = path.split(split).filter(Boolean);
  const name = parts.pop() ?? path;
  if (name !== "data.mdb") return name;
  const generic = ["objectbox", "files", "databases", "data"];
  const from = generic.includes(parts.at(-1)?.toLowerCase() ?? "") ? -2 : -1;
  return parts.slice(from).join(split) || name;
}

export const displayName = (file: { path: string; label: string }) => file.label || shortPath(file.path);
