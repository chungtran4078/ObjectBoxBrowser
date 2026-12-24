import { useState } from "react";
import { type Column, failure } from "./api";
import { fromInput, hasMixedLines, keepLineEndings, toCell, toInput } from "./edits";
import { t } from "./i18n";
import { KindIcon } from "./icons";
import * as json from "./json";
import { Choice, composing, Popover } from "./ui";

/** Edits one value. `check` asks the Rust side, which knows the exact type. */
export function ValueForm(props: {
  at: HTMLElement;
  point?: { x: number; y: number };
  /** For how many selected records. The value is the one of the record that was clicked. */
  records?: number;
  column: Column;
  /** The value in stored form. */
  value: string | null;
  utc: boolean;
  check: (value: string | null) => Promise<string | null>;
  onApply: (value: string | null) => void;
  onClose: () => void;
}) {
  const { column, utc } = props;
  const initial = toInput(column, toCell(column, props.value), utc);
  const [text, setText] = useState(initial ?? "");
  // A field that is only looked at keeps its value, and NULL does not become an empty text.
  const [touched, setTouched] = useState(false);
  const [error, setError] = useState("");
  const isDate = column.kind === "date" || column.kind === "datenano";
  const isLong = column.kind === "text" || column.kind === "list" || column.kind === "bytes";
  const wasJson = column.kind === "text" && !!initial && json.parse(initial) !== null;

  const apply = async (value: string | null) => {
    if (!props.records && value !== null && value === props.value) return props.onClose();
    try {
      const problem = await props.check(value);
      if (problem) setError(problem);
      else props.onApply(value);
    } catch (e) {
      setError(failure(e).message);
    }
  };
  const submit = () => {
    // The other records do not have the shown value yet. For them, NULL has its own button.
    if (!touched) return props.records && props.value !== null ? void apply(props.value) : props.onClose();
    const value = fromInput(column, isLong ? keepLineEndings(text, initial) : text, utc, props.value);
    if (value === null) setError(t.enterDate);
    else void apply(value);
  };
  const input = {
    className: "field value",
    "aria-label": column.name,
    "aria-invalid": !!error,
    autoFocus: true,
    spellCheck: false,
    autoCorrect: "off",
    autoCapitalize: "off",
    value: text,
    onChange: (e: { target: { value: string } }) => {
      setText(e.target.value);
      setTouched(true);
      setError("");
    },
  };

  return (
    <Popover at={props.at} point={props.point} label={t.editNamed(column.name)} onClose={props.onClose}>
      <form
        className={`form${isLong ? " wide" : ""}`}
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <span className="dim name">
          <KindIcon kind={column.kind} />
          <span className="cut">{column.name}</span>
        </span>
        {props.records && <span className="dim">{t.forSelected(props.records)}</span>}
        {column.kind === "bool" ? (
          <Choice
            label={column.name}
            value={text}
            options={[
              ["true", "true"],
              ["false", "false"],
            ]}
            onChange={(next) => {
              setText(next);
              setTouched(true);
            }}
          />
        ) : isLong ? (
          <textarea
            {...input}
            rows={Math.max(2, Math.min(14, text.split("\n").reduce((n, line) => n + 1 + Math.floor(line.length / 48), 0)))}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.shiftKey || composing(e.nativeEvent)) return;
              e.preventDefault();
              submit();
            }}
          />
        ) : (
          <input {...input} type="text" autoComplete="off" />
        )}
        {isDate && (
          <span className="dim">
            {t.dateForm}
            <br />
            {utc ? t.inUtc : t.inLocalTime}
          </span>
        )}
        {isLong && <span className="dim">{t.newLineHint}</span>}
        {touched && hasMixedLines(initial) && <span className="dim">{t.mixedLines}</span>}
        {wasJson && json.parse(text) === null && <span className="dim">{t.notJson}</span>}
        {error && (
          <span className="err" role="alert">
            {error}
          </span>
        )}
        <span className="two">
          {column.kind === "text" && props.value === null && !props.records ? (
            <button type="button" className="btn" onClick={() => void apply("")}>
              {t.setEmpty}
            </button>
          ) : (
            !column.id && (
              <button type="button" className="btn" disabled={!props.records && props.value === null} onClick={() => void apply(null)}>
                {t.setNull}
              </button>
            )
          )}
          <button type="submit" className="btn go">
            {t.done}
          </button>
        </span>
      </form>
    </Popover>
  );
}
