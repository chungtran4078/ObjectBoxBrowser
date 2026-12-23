import { useState } from "react";
import type { Column, Entity, Operator } from "./api";
import { dateParts } from "./format";
import { conditions, type Filter, needsValue } from "./sql";
import { Popover } from "./ui";

const isDate = (column: Column) => column.kind === "date" || column.kind === "datenano";

/** The stored number as the browser's date field wants it. */
function toField(column: Column, value: string, utc: boolean): string {
  if (!isDate(column) || !value) return value;
  const ms = column.kind === "date" ? Number(value) : Number(BigInt(value) / 1_000_000n);
  return dateParts(ms, utc)?.map((part) => part.slice(0, 10)).join("T").slice(0, 19) ?? "";
}

function fromField(column: Column, value: string, utc: boolean): string | null {
  if (!isDate(column)) return value;
  const ms = Date.parse(utc ? `${value}Z` : value);
  if (Number.isNaN(ms)) return null;
  return column.kind === "date" ? String(ms) : String(BigInt(ms) * 1_000_000n);
}

/** The text of a filter chip. */
export function describe(filter: Filter, column: Column | undefined, utc: boolean): [string, string] {
  const label = column && conditions(column).find((c) => c.operator === filter.operator)?.label;
  const value = needsValue(filter.operator) ? filter.value : "";
  const text = column && isDate(column) && value ? toField(column, value, utc).replace("T", " ") : value;
  return [`${filter.column} ${label ?? filter.operator}`, text];
}

export function FilterForm(props: {
  at: HTMLElement;
  entity: Entity;
  initial: Filter;
  isNew: boolean;
  utc: boolean;
  onApply: (filter: Filter) => void;
  onClose: () => void;
}) {
  const { entity, utc } = props;
  const find = (name: string) => entity.columns.find((c) => c.name === name) ?? entity.columns[0];
  const [name, setName] = useState(props.initial.column);
  const column = find(name);
  const allowed = conditions(column);
  const [operator, setOperator] = useState<Operator>(props.initial.operator);
  const [value, setValue] = useState(() => toField(column, props.initial.value, utc));
  const [error, setError] = useState("");

  const change = (next: string) => {
    const target = find(next);
    if (target.kind !== column.kind) setValue(target.kind === "bool" ? "true" : "");
    if (!conditions(target).some((c) => c.operator === operator)) setOperator(conditions(target)[0].operator);
    setName(next);
    setError("");
  };
  const apply = () => {
    if (!needsValue(operator)) return props.onApply({ column: name, operator, value: "" });
    const stored = fromField(column, column.kind === "bool" ? value || "true" : value, utc);
    if (stored === null) return setError("Enter a date.");
    if (column.kind === "number" && !(stored.trim() && Number.isFinite(Number(stored)))) {
      return setError("Enter a number.");
    }
    if (!stored && operator === "contains") return setError("Enter a text.");
    props.onApply({ column: name, operator, value: stored });
  };

  return (
    <Popover at={props.at} label="Filter" onClose={props.onClose}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          apply();
        }}
      >
        <select className="field" aria-label="Column" value={name} onChange={(e) => change(e.target.value)}>
          {entity.columns.map((c) => (
            <option key={c.name}>{c.name}</option>
          ))}
        </select>
        <select
          className="field"
          aria-label="Condition"
          value={operator}
          onChange={(e) => setOperator(e.target.value as Operator)}
        >
          {allowed.map((c) => (
            <option key={c.operator} value={c.operator}>
              {c.label}
            </option>
          ))}
        </select>
        {needsValue(operator) &&
          (column.kind === "bool" ? (
            <select
              className="field"
              aria-label="Value"
              value={value || "true"}
              onChange={(e) => setValue(e.target.value)}
            >
              <option>true</option>
              <option>false</option>
            </select>
          ) : (
            <input
              key={column.kind}
              className="field"
              aria-label="Value"
              placeholder="Value"
              autoFocus
              spellCheck={false}
              autoCorrect="off"
              autoCapitalize="off"
              type={isDate(column) ? "datetime-local" : "text"}
              step={isDate(column) ? 1 : undefined}
              value={value}
              onChange={(e) => {
                setValue(e.target.value);
                setError("");
              }}
            />
          ))}
        {isDate(column) && needsValue(operator) && <span className="dim">{utc ? "In UTC" : "In local time"}</span>}
        {error && <span className="err">{error}</span>}
        <button type="submit" className="btn go">
          {props.isNew ? "Add filter" : "Update filter"}
        </button>
      </form>
    </Popover>
  );
}
