import { type ReactNode, useMemo, useState } from "react";
import type { Cell, Column } from "./api";
import { CellView } from "./Cell";
import { bytes, cellDate, digits } from "./format";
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
              Show {Math.min(size - limit, limit * 9)} more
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

function Field(props: { column: Column; cell: Cell; find: string; utc: boolean }) {
  const { column, cell, find } = props;
  const text = typeof cell === "string" ? cell : null;
  const tree = useMemo(() => (text !== null && text.length <= MAX_PARSED ? json.parse(text) : null), [text]);
  const copy = () =>
    copyText(tree ? json.print(tree) : plain(cell)).then(() => toast(`Copied ${column.name}`), report);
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
        {text.length > MAX_SHOWN && <p className="dim">Only the beginning is shown. Copy to get everything.</p>}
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
    <div className="rec">
      <div className="k">
        <KindIcon kind={column.kind} />
        <span className="cut">
          <Marked text={column.name} find={find} />
        </span>
        {cell !== null && <IconButton icon="copy" title={`Copy ${column.name}`} onClick={copy} />}
      </div>
      <div className="v">{value}</div>
    </div>
  );
}

export function RecordPanel(props: {
  title: string;
  /** Changes with the record. */
  source: string;
  load: () => Promise<Cell[]>;
  columns: Column[];
  utc: boolean;
  onStep: (by: number) => void;
  onClose: () => void;
}) {
  const [find, setFind] = useState("");
  const { value, error, loading } = useLoaded(props.load, [props.source]);
  const wanted = find.trim().toLowerCase();
  const copy = () => {
    if (value) copyText(recordJson(props.columns, value)).then(() => toast("Copied record as JSON"), report);
  };
  return (
    <aside className="card right" aria-label="Record">
      <header>
        <h2 className="grow cut">{props.title}</h2>
        {loading && <Spinner />}
        <IconButton icon="up" title="Previous record" onClick={() => props.onStep(-1)} />
        <IconButton icon="down" title="Next record" onClick={() => props.onStep(1)} />
        <IconButton icon="copy" title="Copy record as JSON" disabled={!value} onClick={copy} />
        <IconButton icon="x" title="Close" onClick={props.onClose} />
      </header>
      <div className="tool">
        <Search label="Search in this record" value={find} onChange={setFind} />
      </div>
      <div className="scroll">
        {error && <p className="empty err">{error}</p>}
        {value &&
          props.columns.map((column, i) => (
            <Field
              key={`${props.source}/${column.name}/${i}`}
              column={column}
              cell={value[i] ?? null}
              find={wanted}
              utc={props.utc}
            />
          ))}
      </div>
    </aside>
  );
}
