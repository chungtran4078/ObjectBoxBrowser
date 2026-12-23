import { useState } from "react";
import type { Column, Entity, Operator } from "./api";
import { dateParts } from "./format";
import { t } from "./i18n";
import { KindIcon } from "./icons";
import { Select } from "./Select";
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
    if (stored === null) return setError(t.enterDate);
    if (column.kind === "number" && !(stored.trim() && Number.isFinite(Number(stored)))) {
      return setError(t.enterNumber);
    }
    if (!stored && operator === "contains") return setError(t.enterText);
    props.onApply({ column: name, operator, value: stored });
  };

  return (
    <Popover at={props.at} label={t.filter} onClose={props.onClose}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          apply();
        }}
      >
        <Select
          label={t.column}
          value={name}
          options={entity.columns.map((c) => ({ value: c.name, text: c.name, icon: <KindIcon kind={c.kind} /> }))}
          onChange={change}
        />
        <Select
          label={t.condition}
          value={operator}
          options={allowed.map((c) => ({ value: c.operator, text: c.label }))}
          onChange={setOperator}
        />
        {needsValue(operator) &&
          (column.kind === "bool" ? (
            <Select
              label={t.value}
              value={value || "true"}
              options={["true", "false"].map((text) => ({ value: text, text }))}
              onChange={setValue}
            />
          ) : (
            <input
              key={column.kind}
              className="field"
              aria-label={t.value}
              placeholder={t.value}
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
        {isDate(column) && needsValue(operator) && <span className="dim">{utc ? t.inUtc : t.inLocalTime}</span>}
        {error && <span className="err">{error}</span>}
        <button type="submit" className="btn go">
          {props.isNew ? t.addFilter : t.updateFilter}
        </button>
      </form>
    </Popover>
  );
}
