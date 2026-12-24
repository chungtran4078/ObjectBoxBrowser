import type { Column, Entity, Operator } from "./api";
import { t } from "./i18n";

export interface Filter {
  column: string;
  operator: Operator;
  value: string;
}

export interface Sort {
  column: string;
  descending: boolean;
}

export interface Condition {
  operator: Operator;
  label: string;
}

/** The conditions that make sense for a column. */
export function conditions(column: Column): Condition[] {
  const nulls: Condition[] = [
    { operator: "is_null", label: t.isNull },
    { operator: "is_not_null", label: t.isNotNull },
  ];
  switch (column.kind) {
    case "text":
      return [
        { operator: "contains", label: t.contains },
        { operator: "equals", label: "=" },
        { operator: "differs", label: "≠" },
        ...nulls,
      ];
    case "list":
      return [{ operator: "contains", label: t.contains }, ...nulls];
    case "date":
    case "datenano":
      return [
        { operator: "greater", label: t.after },
        { operator: "less", label: t.before },
        ...nulls,
      ];
    case "bool":
      return [{ operator: "equals", label: "=" }, ...nulls];
    case "bytes":
      return nulls;
    default:
      return [
        { operator: "equals", label: "=" },
        { operator: "differs", label: "≠" },
        { operator: "greater", label: ">" },
        { operator: "less", label: "<" },
        ...nulls,
      ];
  }
}

export const needsValue = (operator: Operator) => operator !== "is_null" && operator !== "is_not_null";

const RESERVED = new Set(
  ("add all alter and as autoincrement between case check collate commit constraint create cross current_date " +
    "current_time current_timestamp default deferrable delete distinct drop else escape except exists foreign from " +
    "full group having in index inner insert intersect into is isnull join left limit natural not notnull null on or " +
    "order outer primary references returning right select set table then to transaction union unique update using " +
    "values when where")
    .split(" "),
);

export const quoteName = (name: string) =>
  /^[A-Za-z_][A-Za-z0-9_]*$/.test(name) && !RESERVED.has(name.toLowerCase())
    ? name
    : `"${name.replaceAll('"', '""')}"`;

const quoteText = (text: string) => `'${text.replaceAll("'", "''")}'`;

/** Line ends that the editor would change, and the character that ends SQL, are written as numbers. */
const textLiteral = (text: string) =>
  text
    .split(/([\r\0])/)
    .map((part, i) => (i % 2 ? `char(${part.charCodeAt(0)})` : quoteText(part)))
    .filter((part, _, all) => all.length === 1 || part !== "''")
    .join(" || ");

/** A value in the form of `Change.set`. */
export function literal(column: Column, value: string | null): string {
  if (value === null) return "NULL";
  switch (column.kind) {
    case "text":
    case "list":
    case null:
      return textLiteral(value);
    case "bytes":
      return `x'${value.replace(/\s/g, "")}'`;
    case "bool":
      return value;
    default:
      // SQL has no unsigned numbers. It shows the largest ones as negative, and reads them so too.
      if (/^-?\d+$/.test(value)) return String(BigInt.asIntN(64, BigInt(value)));
      return Number.isFinite(Number(value)) ? value : "NULL";
  }
}

/** An UPDATE to start from, and where the cursor belongs in it. */
export function toUpdate(entity: Entity, column: Column, value: string | null, ids: string[], note = "") {
  const start = `UPDATE ${quoteName(entity.name)}\nSET ${quoteName(column.name)} = ${literal(column, value)}`;
  const id = quoteName(entity.columns.find((c) => c.id)?.name ?? "rowid");
  const where = ids.length === 1 ? `= ${ids[0]}` : `IN (${ids.join(", ")})`;
  return {
    sql: `${start}${note && ` -- ${note}`}\nWHERE ${id} ${where}`,
    // Inside the quotes.
    cursor: start.endsWith("'") ? start.length - 1 : start.length,
  };
}

/** The grid's view as a query. */
export function toSql(entity: Entity, visible: string[], filters: Filter[], sort: Sort | null): string {
  const all = entity.columns.map((c) => c.name);
  const same = visible.length === all.length && visible.every((name, i) => name === all[i]);
  let sql = `SELECT ${same ? "*" : visible.map(quoteName).join(", ")}\nFROM ${quoteName(entity.name)}`;
  filters.forEach((filter, i) => {
    const column = entity.columns.find((c) => c.name === filter.column);
    sql += `${i ? "\n  AND" : "\nWHERE"} ${quoteName(filter.column)} ${comparison(filter, column)}`;
  });
  if (sort) sql += `\nORDER BY ${quoteName(sort.column)}${sort.descending ? " DESC" : ""}`;
  return sql;
}

function comparison({ operator, value }: Filter, column?: Column): string {
  const literal =
    column?.kind === "text" || column?.kind === "list"
      ? quoteText(value)
      : column?.kind === "bool"
        ? String(Number(value === "true"))
        : value.trim();
  switch (operator) {
    case "contains": {
      const escaped = value.replace(/[\\%_]/g, "\\$&");
      return `LIKE ${quoteText(`%${escaped}%`)}${escaped === value ? "" : " ESCAPE '\\'"}`;
    }
    case "equals":
      return `= ${literal}`;
    case "differs":
      return `IS NOT ${literal}`;
    case "greater":
      return `> ${literal}`;
    case "less":
      return `< ${literal}`;
    case "is_null":
      return "IS NULL";
    case "is_not_null":
      return "IS NOT NULL";
  }
}
