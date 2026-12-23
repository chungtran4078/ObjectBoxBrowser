import { type ReactNode, useMemo, useState } from "react";
import type { Cell, Column } from "./api";
import { CellView } from "./Cell";
import { type Change, toCell } from "./edits";
import { bytes, cellDate, digits } from "./format";
import { t } from "./i18n";
import { KindIcon } from "./icons";
import * as json from "./json";
import { copyText } from "./platform";
import { IconButton, report, Search, Spinner, toast, useLoaded } from "./ui";

/** Larger texts are shown as they are. */
const MAX_PARSED = 5_000_000;
const MAX_SHOWN = 200_000;
const STEP = 100;

function Marked({ text, find }: { text: string; find: string }) {
  if (!find) return text;
  const lower = text.toLowerCase();
  // Lower case can have another length in a few languages. Then the positions do not match.
  if (lower.length !== text.length) return text;
  const parts: ReactNode[] = [];
  let from = 0;
  for (let at = lower.indexOf(find); at >= 0 && parts.length < 1000; at = lower.indexOf(find, from)) {
    parts.push(text.slice(from, at), <mark key={at}>{text.slice(at, at + find.length)}</mark>);
    from = at + find.length;
  }
  return parts.length ? [...parts, text.slice(from)] : text;
}

function Tree(props: { name?: string; node: json.Node; find: string; depth: number }) {
  const { node, find, depth } = props;
  const nested = node.type === "object" || node.type === "array";
  const [chosen, setChosen] = useState<boolean | null>(null);
  const [limit, setLimit] = useState(STEP);
  const found = useMemo(() => find !== "" && nested && json.contains(node, find), [find, node, nested]);
  const name = props.name !== undefined && (
    <>
      <span className="key">
        <Marked text={props.name} find={find} />
      </span>
      {": "}
    </>
  );
  if (!nested) {
    const text = node.type === "string" ? JSON.stringify(node.text) : node.text;
    return (
      <div className="leaf">
        {name}
        <span className={node.type === "string" ? "js" : "jn"}>
          <Marked text={text} find={find} />
        </span>
      </div>
    );
  }
  const size = node.items.length;
  const open = size > 0 && (find ? found || depth === 0 : (chosen ?? (depth < 2 && size <= STEP)));
  const items: [string | undefined, json.Node][] =
    node.type === "object" ? node.items : node.items.map((item, i) => [String(i), item]);
  return (
    <div>
      <button
        type="button"
        className="fold"
        aria-expanded={open}
        disabled={size === 0}
        onClick={() => setChosen(!open)}
      >
        {name}
        <span className="dim">{node.type === "array" ? `[${size}]` : `{${size}}`}</span>
      </button>
      {open && (
        <div className="inner">
          {items.slice(0, limit).map(([key, item], i) => (
            <Tree key={i} name={key} node={item} find={find} depth={depth + 1} />
          ))}
          {size > limit && (
            <button type="button" className="act" onClick={() => setLimit(limit * 10)}>
              {t.showMore(Math.min(size - limit, limit * 9))}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** What a field contains, as text for the clipboard. */
function plain(cell: Cell): string {
  if (cell === null) return "";
  if (typeof cell === "object" && "hex" in cell) return cell.hex;
  return typeof cell === "string" ? cell : digits(cell);
}

/** The record as formatted JSON with all digits. */
export function recordJson(columns: Column[], values: Cell[]): string {
  const items = columns.map((column, i): [string, json.Node] => {
    const cell = values[i];
    if (typeof cell === "string") return [column.name, json.parse(cell) ?? { type: "string", text: cell }];
    if (cell !== null && typeof cell === "object") {
      if ("hex" in cell) return [column.name, { type: "string", text: cell.hex }];
      const number = digits(cell);
      return [column.name, /^-?\d+$/.test(number) ? { type: "literal", text: number } : { type: "literal", text: "null" }];
    }
    return [column.name, { type: "literal", text: String(cell) }];
  });
  return json.print({ type: "object", items });
}

function Field(props: {
  column: Column;
  cell: Cell;
  find: string;
  utc: boolean;
  changed: boolean;
  onEdit?: (at: HTMLElement) => void;
}) {
  const { column, cell, find } = props;
  const text = typeof cell === "string" ? cell : null;
  const tree = useMemo(() => (text !== null && text.length <= MAX_PARSED ? json.parse(text) : null), [text]);
  const copy = () =>
    copyText(tree ? json.print(tree) : plain(cell)).then(() => toast(t.copiedNamed(column.name)), report);
  const date = cellDate(column.kind, cell, props.utc);
  let value: ReactNode;
  if (tree) {
    value = (
      <div className="tree">
        <Tree node={tree} find={find} depth={0} />
      </div>
    );
  } else if (text) {
    value = (
      <>
        <Marked text={text.slice(0, MAX_SHOWN)} find={find} />
        {text.length > MAX_SHOWN && <p className="dim">{t.onlyBeginning}</p>}
      </>
    );
  } else if (cell !== null && typeof cell === "object" && "hex" in cell) {
    const groups = cell.hex.slice(0, 4096).match(/.{1,2}/g) ?? [];
    value = (
      <>
        {groups.join(" ")}
        {cell.hex.length > 4096 && "…"} <span className="size">{bytes(cell.size)}</span>
      </>
    );
  } else {
    value = (
      <>
        <CellView kind={column.kind} cell={cell} utc={props.utc} />
        {date && <span className="size">{digits(cell)}</span>}
      </>
    );
  }
  return (
    <div className={props.changed ? "rec changed" : "rec"}>
      <div className="k">
        <KindIcon kind={column.kind} />
        <span className="cut">
          <Marked text={column.name} find={find} />
        </span>
        {props.changed && <span className="badge">{t.badgeChanged}</span>}
        <span className={props.onEdit ? "acts edit" : "acts"}>
          {props.onEdit && <IconButton icon="pencil" title={t.editNamed(column.name)} onClick={props.onEdit} />}
          {cell !== null && <IconButton icon="copy" title={t.copyNamed(column.name)} onClick={copy} />}
        </span>
      </div>
      <div className="v">{value}</div>
    </div>
  );
}

export function RecordPanel(props: {
  title: (id: string) => string;
  /** Changes with the record. */
  source: string;
  /** The ID is empty for a new record. */
  load: () => Promise<{ id: string; values: Cell[] }>;
  columns: Column[];
  utc: boolean;
  onStep?: (by: number) => void;
  onClose: () => void;
  /** Buttons for the whole record. */
  actions?: (id: string) => ReactNode;
  change: (id: string) => Change | undefined;
  /** Undefined if the column cannot be edited. */
  onEdit?: (id: string, column: Column) => ((at: HTMLElement, cell: Cell) => void) | undefined;
}) {
  const [find, setFind] = useState("");
  const { source } = props;
  const { value: loaded, error, loading } = useLoaded(async () => ({ ...(await props.load()), source }), [source]);
  // The record before stays visible while the next one loads, but cannot be changed any more.
  const isCurrent = loaded?.source === source;
  const stored = loaded?.values;
  const id = loaded?.id ?? "";
  const change = loaded && props.change(id);
  // What the record will be, not what it is.
  const value =
    stored &&
    props.columns.map((column, i) =>
      change && Object.hasOwn(change.set, column.name) ? toCell(column, change.set[column.name]) : (stored[i] ?? null),
    );
  const wanted = find.trim().toLowerCase();
  const copy = () => {
    if (value) copyText(recordJson(props.columns, value)).then(() => toast(t.copiedRecord), report);
  };
  return (
    <aside className="card right" aria-label={t.record}>
      <header>
        <h2 className="grow cut">{props.title(id)}</h2>
        {loading && <Spinner />}
        {id && props.actions && (
          <span className="acts" inert={!isCurrent}>
            {props.actions(id)}
          </span>
        )}
        {props.onStep && (
          <>
            <IconButton icon="up" title={t.previousRecord} onClick={() => props.onStep?.(-1)} />
            <IconButton icon="down" title={t.nextRecord} onClick={() => props.onStep?.(1)} />
          </>
        )}
        <IconButton icon="copy" title={t.copyRecord} disabled={!value} onClick={copy} />
        <IconButton icon="x" title={t.close} onClick={props.onClose} />
      </header>
      <div className="tool">
        <Search label={t.searchRecord} value={find} onChange={setFind} />
      </div>
      <div className="scroll">
        {error && <p className="empty err">{error}</p>}
        {change?.action === "delete" && <p className="note gone-note">{t.willBeDeleted}</p>}
        {stored &&
          value?.map((cell, i) => {
            const column = props.columns[i];
            const edit = change?.action === "delete" ? undefined : props.onEdit?.(id, column);
            return (
              <Field
                key={`${props.source}/${column.name}/${i}`}
                column={column}
                cell={cell}
                find={wanted}
                utc={props.utc}
                changed={!!change && Object.hasOwn(change.set, column.name)}
                onEdit={edit && ((at) => isCurrent && edit(at, stored[i] ?? null))}
              />
            );
          })}
      </div>
    </aside>
  );
}
