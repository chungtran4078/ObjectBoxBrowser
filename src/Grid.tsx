import { memo, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Cell, Kind } from "./api";
import { CellView, isNumeric } from "./Cell";
import { type Change, toCell } from "./edits";
import { LanguageContext, t } from "./i18n";
import { Icon, KindIcon } from "./icons";
import { isMac } from "./platform";
import { useLatest } from "./ui";

const ROW = 34;
const HEAD = 35;
const PAGE = 100;
const MAX_PAGES = 40;
const OVERSCAN = 8;
const MIN_THUMB = 30;
const SELECT_WIDTH = 42;
export const MIN_WIDTH = 56;

export interface GridColumn {
  key: string;
  name: string;
  kind: Kind | null;
  width: number;
  /** Position of the value in a row. */
  index: number;
}

export type Row = Cell[];

interface Props {
  /** Changes whenever the rows are different ones. */
  source: string;
  total: number;
  fetchRows: (start: number, end: number) => Promise<Row[]>;
  columns: GridColumn[];
  utc: boolean;
  current: number | null;
  onCurrent: (index: number, row: Row | undefined) => void;
  /** Changes when the current row should be scrolled into view. */
  reveal?: number;
  sort?: { column: string; descending: boolean } | null;
  onHeader?: (key: string, at: HTMLElement) => void;
  onResize: (key: string, width: number) => void;
  onReorder?: (key: string, before: string | null) => void;
  /** IDs in the first position of a row, if rows can be selected. */
  selected?: Set<string>;
  onSelect?: (index: number, row: Row, range: boolean) => void;
  /** Changes that are not in the file yet, by ID. */
  changes?: Map<string, Change>;
  /** On double-click, and on Enter while `editing`. */
  onEdit?: (row: Row, column: string, at: HTMLElement) => void;
  editing?: boolean;
  /** On right-click. */
  onMenu?: (menu: GridMenu) => void;
  /** On the Delete key, with the current row. */
  onDelete?: (row: Row | undefined) => void;
}

export interface GridMenu {
  index: number;
  row: Row;
  column: string | undefined;
  /** Gets the focus back. */
  at: HTMLElement;
  point: { x: number; y: number };
}

/** Loads pages of rows as they come into view. */
function useRows(source: string, total: number, fetchRows: Props["fetchRows"]) {
  const [loads, redraw] = useState(0);
  const cache = useRef({ source, pages: new Map<number, Row[]>(), loading: new Set<number>() });
  const fetch = useLatest(fetchRows);
  if (cache.current.source !== source) {
    cache.current = { source, pages: new Map(), loading: new Set() };
  }
  const load = useCallback(
    (first: number, last: number) => {
      const { pages, loading } = cache.current;
      const mine = cache.current;
      for (let page = Math.floor(first / PAGE); page <= Math.floor(last / PAGE); page++) {
        const known = pages.get(page);
        const wanted = Math.min(PAGE, total - page * PAGE);
        if (known) {
          // Moves the page to the end, so that the oldest one is dropped first.
          pages.delete(page);
          pages.set(page, known);
        }
        if (loading.has(page) || wanted <= 0 || (known && known.length >= wanted)) continue;
        loading.add(page);
        fetch
          .current(page * PAGE, page * PAGE + wanted)
          .then((rows) => {
            pages.set(page, rows);
            for (const old of pages.keys()) {
              if (pages.size <= MAX_PAGES) break;
              pages.delete(old);
            }
          })
          // The rows stay empty. The view that started the query shows the reason.
          .catch(() => pages.set(page, Array.from({ length: wanted }, () => [])))
          .finally(() => {
            loading.delete(page);
            if (cache.current === mine) redraw((n) => n + 1);
          });
      }
    },
    [total, source],
  );
  const row = (index: number): Row | undefined =>
    cache.current.pages.get(Math.floor(index / PAGE))?.[index % PAGE];
  return { row, load, loads };
}

/**
 * Draws only the visible rows and scrolls them itself. A scrolling element as high as all rows
 * would be simpler, but WebKit then uses more than a gigabyte of graphics memory while scrolling.
 */
export function Grid(props: Props) {
  const { total, columns, source } = props;
  const frame = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);
  /** The column of the last click, which Enter edits. */
  const picked = useRef<string | null>(null);
  const [height, setHeight] = useState(0);
  /** Position in the full list of rows, in pixels. */
  const [top, setTop] = useState(0);
  const { row, load, loads } = useRows(source, total, props.fetchRows);

  const view = Math.max(0, height - HEAD);
  const maxTop = Math.max(0, total * ROW - view);
  const at = Math.min(top, maxTop);
  const first = Math.max(0, Math.floor(at / ROW) - OVERSCAN);
  const last = Math.min(total - 1, Math.ceil((at + view) / ROW) + OVERSCAN);
  const scrollTo = (next: number) => setTop(Math.max(0, Math.min(maxTop, next)));

  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    // Without the horizontal scrollbar, if it takes space.
    const measure = () => setHeight(element.clientHeight);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(() => setTop(0), [source]);

  useEffect(() => {
    if (total > 0 && last >= first) load(first, last);
    // Also after each load: more rows may have been found since it started.
  }, [first, last, total, load, loads]);

  const wheel = useLatest((e: WheelEvent) => {
    if (e.ctrlKey || e.shiftKey || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
    e.preventDefault();
    const by = e.deltaMode === 1 ? e.deltaY * ROW : e.deltaMode === 2 ? e.deltaY * view : e.deltaY;
    setTop((old) => Math.max(0, Math.min(maxTop, Math.min(old, maxTop) + by)));
  });
  useEffect(() => {
    const element = frame.current;
    const listener = (e: WheelEvent) => wheel.current(e);
    element?.addEventListener("wheel", listener, { passive: false });
    return () => element?.removeEventListener("wheel", listener);
  }, [wheel]);

  const revealRow = (index: number) => {
    if (index * ROW < at) scrollTo(index * ROW);
    else if ((index + 1) * ROW > at + view) scrollTo((index + 1) * ROW - view);
  };
  const { current, reveal } = props;
  useEffect(() => {
    if (reveal && current !== null) revealRow(current);
  }, [reveal]);

  const go = (index: number) => {
    const target = Math.max(0, Math.min(total - 1, index));
    props.onCurrent(target, row(target));
    revealRow(target);
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.metaKey || e.ctrlKey || e.altKey || !total) return;
    const page = Math.max(1, Math.floor(view / ROW) - 1);
    const from = current ?? -1;
    const target = {
      ArrowDown: from + 1,
      ArrowUp: from - 1,
      PageDown: from + page,
      PageUp: from - page,
      Home: 0,
      End: total - 1,
    }[e.key];
    if (target !== undefined) {
      e.preventDefault();
      go(target);
    } else if (e.key === " " && props.onSelect && current !== null) {
      const values = row(current);
      e.preventDefault();
      if (values?.length) props.onSelect(current, values, e.shiftKey);
    } else if (e.key === "Enter" && props.onEdit && props.editing && current !== null) {
      const values = row(current);
      const cells = [...(frame.current?.querySelectorAll<HTMLElement>('.row[aria-selected="true"] .cell') ?? [])];
      const at = Math.max(0, columns.findIndex((column) => column.key === picked.current));
      e.preventDefault();
      if (values?.length && cells[at]) props.onEdit(values, columns[at].key, cells[at]);
    } else if ((e.key === "Delete" || (isMac && e.key === "Backspace")) && props.onDelete && !e.shiftKey) {
      // Not the button or checkbox inside that may have the focus.
      e.preventDefault();
      if (!e.repeat) props.onDelete(current === null ? undefined : row(current));
    }
  };
  const onContextMenu = (e: React.MouseEvent) => {
    const at = frame.current;
    const target = e.target as Element;
    // From the keyboard, the event comes from the grid itself.
    const byKey = target === at;
    const line = byKey ? at.querySelector('.row[aria-selected="true"]') : target.closest(".row");
    if (!props.onMenu || !at || !line) return;
    e.preventDefault();
    const index = Number(line.getAttribute("aria-rowindex")) - 2;
    const values = row(index);
    if (!values?.length) return;
    const cells = [...line.querySelectorAll(".cell")];
    const place = byKey ? Math.max(0, columns.findIndex((c) => c.key === picked.current)) : cells.indexOf(target.closest(".cell") as Element);
    const box = (cells[place] ?? line).getBoundingClientRect();
    const point = byKey ? { x: box.left, y: box.bottom } : { x: e.clientX, y: e.clientY };
    at.focus({ preventScroll: true });
    props.onMenu({ index, row: values, column: columns[place]?.key, at, point });
  };

  const select = !!props.onSelect;
  const template = `${select ? `${SELECT_WIDTH}px ` : ""}${columns.map((c) => `${c.width}px`).join(" ")}`;
  const width = columns.reduce((sum, c) => sum + c.width, select ? SELECT_WIDTH : 0);
  const rows = [];
  for (let index = first; index <= last; index++) {
    const values = row(index);
    rows.push(
      <GridRow
        key={index}
        index={index}
        y={index * ROW - at}
        values={values}
        columns={columns}
        template={template}
        utc={props.utc}
        isCurrent={index === current}
        isSelected={select ? !!values && props.selected?.has(values[0] as string) === true : null}
        onCurrent={props.onCurrent}
        onSelect={props.onSelect}
        picked={picked}
        change={props.changes?.get(values?.[0] as string)}
        onEdit={props.onEdit}
      />,
    );
  }

  return (
    <div
      className="grid"
      ref={frame}
      role="grid"
      aria-rowcount={total + 1}
      aria-colcount={columns.length}
      tabIndex={0}
      onKeyDown={onKeyDown}
      onContextMenu={onContextMenu}
    >
      <div className="across" ref={box}>
        <div className="canvas" style={{ width }}>
          <Header {...props} template={template} select={select} box={box} />
          <div className="rows">{rows}</div>
        </div>
      </div>
      {maxTop > 0 && <Scrollbar at={at} max={maxTop} view={view} total={total} onScroll={scrollTo} />}
    </div>
  );
}

function Scrollbar(props: {
  at: number;
  max: number;
  view: number;
  total: number;
  onScroll: (top: number) => void;
}) {
  const { at, max, view, total } = props;
  const [dragging, setDragging] = useState(false);
  const scroll = useLatest(props.onScroll);
  const thumb = Math.max(MIN_THUMB, (view / (max + view)) * view);
  const range = Math.max(1, view - thumb);
  const y = (at / max) * range;

  const press = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const track = e.currentTarget;
    const pointer = e.clientY - track.getBoundingClientRect().top;
    const grip = pointer >= y && pointer <= y + thumb ? pointer - y : thumb / 2;
    const move = (clientY: number) =>
      scroll.current(((clientY - track.getBoundingClientRect().top - grip) / range) * max);
    const onMove = (m: PointerEvent) => move(m.clientY);
    move(e.clientY);
    setDragging(true);
    track.setPointerCapture(e.pointerId);
    track.addEventListener("pointermove", onMove);
    const end = () => {
      track.removeEventListener("pointermove", onMove);
      setDragging(false);
    };
    track.addEventListener("lostpointercapture", end, { once: true });
  };

  return (
    <div className="track" style={{ height: view }} onPointerDown={press} aria-hidden="true">
      <div className={`thumb${dragging ? " on" : ""}`} style={{ height: thumb, transform: `translateY(${y}px)` }}>
        {dragging && <span className="where">{t.row(Math.min(total, Math.floor(at / ROW) + 1))}</span>}
      </div>
    </div>
  );
}

const GridRow = memo(function GridRow(props: {
  index: number;
  y: number;
  values: Row | undefined;
  columns: GridColumn[];
  template: string;
  utc: boolean;
  isCurrent: boolean;
  isSelected: boolean | null;
  onCurrent: Props["onCurrent"];
  onSelect: Props["onSelect"];
  change: Change | undefined;
  picked: React.RefObject<string | null>;
  onEdit: Props["onEdit"];
}) {
  const { index, values, columns, change, onEdit } = props;
  useContext(LanguageContext);
  return (
    <div
      className={change?.action === "delete" ? "row gone" : "row"}
      role="row"
      title={change?.action === "delete" ? t.badgeDeleted : undefined}
      aria-rowindex={index + 2}
      aria-selected={props.isCurrent}
      style={{ gridTemplateColumns: props.template, transform: `translateY(${props.y}px)` }}
      onClick={() => props.onCurrent(index, values)}
    >
      {props.isSelected !== null && (
        <label className="check" onClick={(e) => e.stopPropagation()}>
          <input
            type="checkbox"
            aria-label={t.selectRow(index + 1)}
            checked={props.isSelected}
            onChange={(e) =>
              values?.length && props.onSelect?.(index, values, (e.nativeEvent as MouseEvent).shiftKey)
            }
          />
        </label>
      )}
      {columns.map((column) => {
        const isChanged = change && Object.hasOwn(change.set, column.key);
        const cell = isChanged ? toCell(column, change.set[column.key]) : values?.[column.index];
        return (
          <div
            key={column.key}
            role="gridcell"
            className={`cell${values && isNumeric(column.kind, cell ?? null) ? " right-aligned" : ""}${isChanged ? " changed" : ""}`}
            title={isChanged ? t.badgeChanged : undefined}
            onClick={() => void (props.picked.current = column.key)}
            onDoubleClick={onEdit && ((e) => values?.length && onEdit(values, column.key, e.currentTarget))}
          >
            {values ? values.length > 0 && <CellView kind={column.kind} cell={cell ?? null} utc={props.utc} /> : <span className="wait" />}
          </div>
        );
      })}
    </div>
  );
});

function Header(
  props: Props & { template: string; select: boolean; box: React.RefObject<HTMLDivElement | null> },
) {
  const { columns, sort } = props;
  const [drag, setDrag] = useState<{ key: string; before: string | null; x: number } | null>(null);
  const moved = useRef(false);

  const resize = (e: React.PointerEvent, column: GridColumn) => {
    e.preventDefault();
    e.stopPropagation();
    const start = e.clientX;
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) =>
      props.onResize(column.key, Math.max(MIN_WIDTH, column.width + m.clientX - start));
    target.addEventListener("pointermove", move);
    target.addEventListener("lostpointercapture", () => target.removeEventListener("pointermove", move), {
      once: true,
    });
  };

  const fit = (index: number) => {
    const child = index + (props.select ? 2 : 1);
    const cells = props.box.current?.querySelectorAll<HTMLElement>(
      `.row > :nth-child(${child}), .head > :nth-child(${child}) .title`,
    );
    const range = document.createRange();
    let widest = 0;
    for (const cell of cells ?? []) {
      range.selectNodeContents(cell);
      const extra = cell.classList.contains("title") ? 64 : 28;
      widest = Math.max(widest, range.getBoundingClientRect().width + extra);
    }
    props.onResize(columns[index].key, Math.max(MIN_WIDTH, Math.min(640, Math.ceil(widest))));
  };

  const reorder = (e: React.PointerEvent, column: GridColumn) => {
    moved.current = false;
    if (!props.onReorder || e.button !== 0) return;
    const start = e.clientX;
    const head = (e.currentTarget as HTMLElement).closest(".head");
    let before: string | null | undefined;
    const move = (m: PointerEvent) => {
      if (!head || (!moved.current && Math.abs(m.clientX - start) < 6)) return;
      moved.current = true;
      const left = head.getBoundingClientRect().left;
      const cells = [...head.querySelectorAll<HTMLElement>(".h")];
      const next = cells.findIndex((c) => {
        const area = c.getBoundingClientRect();
        return m.clientX < area.left + area.width / 2;
      });
      const edge = next < 0 ? cells[cells.length - 1].getBoundingClientRect().right : cells[next].getBoundingClientRect().left;
      before = next < 0 ? null : columns[next].key;
      setDrag({ key: column.key, before, x: edge - left });
    };
    const end = (e: Event) => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", end);
      removeEventListener("pointercancel", end);
      setDrag(null);
      // The click that ends the drag comes right after this.
      setTimeout(() => {
        moved.current = false;
      });
      if (e.type === "pointerup" && moved.current && before !== undefined && before !== column.key) {
        props.onReorder?.(column.key, before);
      }
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", end);
    addEventListener("pointercancel", end);
  };

  return (
    <div className="head" role="row" aria-rowindex={1} style={{ gridTemplateColumns: props.template }}>
      {props.select && <span role="columnheader" aria-label={t.selection} />}
      {columns.map((column, i) => {
        const sorted = sort?.column === column.key ? sort : null;
        return (
          <div
            key={column.key}
            role="columnheader"
            aria-sort={sorted ? (sorted.descending ? "descending" : "ascending") : undefined}
            className={`h${sorted ? " on" : ""}${drag?.key === column.key ? " moving" : ""}`}
          >
            <button
              type="button"
              className="title"
              disabled={!props.onHeader}
              onPointerDown={(e) => reorder(e, column)}
              onClick={(e) => !moved.current && props.onHeader?.(column.key, e.currentTarget)}
            >
              <KindIcon kind={column.kind} />
              <span className="cut">{column.name}</span>
              {props.onHeader && (
                <span className="caret">
                  <Icon name={sorted && !sorted.descending ? "up" : "down"} />
                </span>
              )}
            </button>
            <span
              className="edge"
              title={t.resizeHint}
              onPointerDown={(e) => resize(e, column)}
              onDoubleClick={() => fit(i)}
            />
          </div>
        );
      })}
      {drag && <span className="drop-line" style={{ left: drag.x }} />}
    </div>
  );
}
