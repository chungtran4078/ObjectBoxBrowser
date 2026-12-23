import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Cell, Kind } from "./api";
import { CellView, isNumeric } from "./Cell";
import { count } from "./format";
import { Icon, KindIcon } from "./icons";
import { useLatest } from "./ui";

const ROW = 34;
const HEAD = 35;
const PAGE = 100;
const MAX_PAGES = 40;
const OVERSCAN = 8;
/** Browsers limit the height of an element. Above this, the scrollbar covers more than one pixel per pixel. */
const MAX_HEIGHT = 12_000_000;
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
}

/** Loads pages of rows as they come into view. */
function useRows(source: string, total: number, fetchRows: Props["fetchRows"]) {
  const [, redraw] = useState(0);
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
  return { row, load };
}

export function Grid(props: Props) {
  const { total, columns, source } = props;
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  /** Position in the full list of rows, in pixels. */
  const [top, setTop] = useState(0);
  const expected = useRef(0);
  const { row, load } = useRows(source, total, props.fetchRows);

  const full = total * ROW;
  const view = Math.max(0, size.height - HEAD);
  const height = Math.min(full, MAX_HEIGHT);
  const maxTop = Math.max(0, full - view);
  const maxScroll = Math.max(0, height - view);
  const scaled = full > MAX_HEIGHT;
  const at = Math.min(top, maxTop);
  const first = Math.max(0, Math.floor(at / ROW) - OVERSCAN);
  const last = Math.min(total - 1, Math.ceil((at + view) / ROW) + OVERSCAN);

  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const measure = () => setSize({ width: element.clientWidth, height: element.clientHeight });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const scrollTo = useCallback(
    (next: number) => {
      const element = box.current;
      if (!element) return;
      const target = Math.max(0, Math.min(maxTop, next));
      expected.current = scaled ? Math.round((target / maxTop) * maxScroll) : target;
      element.scrollTop = expected.current;
      setTop(target);
    },
    [maxTop, maxScroll, scaled],
  );

  useLayoutEffect(() => {
    if (box.current) box.current.scrollTop = 0;
    expected.current = 0;
    setTop(0);
  }, [source]);

  useEffect(() => {
    if (total > 0 && last >= first) load(first, last);
  }, [first, last, total, load]);

  const onScroll = () => {
    const element = box.current;
    if (!element) return;
    // Our own change of the scrollbar already has the exact position.
    if (scaled && Math.abs(element.scrollTop - expected.current) < 1) return;
    expected.current = -1;
    setTop(scaled ? (element.scrollTop / maxScroll) * maxTop : element.scrollTop);
  };

  // With a compressed scrollbar, the wheel would jump over rows.
  const wheel = useLatest((e: WheelEvent) => {
    if (!scaled || e.ctrlKey || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
    e.preventDefault();
    scrollTo(at + (e.deltaMode === 1 ? e.deltaY * ROW : e.deltaY));
  });
  useEffect(() => {
    const element = box.current;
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
    }
  };

  const select = !!props.onSelect;
  const template = `${select ? `${SELECT_WIDTH}px ` : ""}${columns.map((c) => `${c.width}px`).join(" ")}`;
  const width = columns.reduce((sum, c) => sum + c.width, select ? SELECT_WIDTH : 0);
  const shift = scaled && maxScroll ? (at / maxTop) * maxScroll - at : 0;
  const rows = [];
  for (let index = first; index <= last; index++) {
    const values = row(index);
    rows.push(
      <GridRow
        key={index}
        index={index}
        y={index * ROW + shift}
        values={values}
        columns={columns}
        template={template}
        utc={props.utc}
        isCurrent={index === current}
        isSelected={select ? !!values && props.selected?.has(values[0] as string) === true : null}
        onCurrent={props.onCurrent}
        onSelect={props.onSelect}
      />,
    );
  }

  return (
    <div
      className="grid"
      ref={box}
      role="grid"
      aria-rowcount={total + 1}
      aria-colcount={columns.length}
      tabIndex={0}
      onScroll={onScroll}
      onKeyDown={onKeyDown}
    >
      <div className="canvas" style={{ width, minWidth: "100%", height: height + HEAD }}>
        <Header {...props} template={template} select={select} box={box} />
        <div className="rows">{rows}</div>
      </div>
      {scaled && at > 0 && (
        <div className="where" aria-hidden="true">
          Row {count(Math.min(total, Math.floor(at / ROW) + 1))}
        </div>
      )}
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
}) {
  const { index, values, columns } = props;
  return (
    <div
      className="row"
      role="row"
      aria-rowindex={index + 2}
      aria-selected={props.isCurrent}
      style={{ gridTemplateColumns: props.template, transform: `translateY(${props.y}px)` }}
      onClick={() => props.onCurrent(index, values)}
    >
      {props.isSelected !== null && (
        <label className="check" onClick={(e) => e.stopPropagation()}>
          <input
            type="checkbox"
            aria-label={`Select row ${index + 1}`}
            checked={props.isSelected}
            onChange={(e) =>
              values?.length && props.onSelect?.(index, values, (e.nativeEvent as MouseEvent).shiftKey)
            }
          />
        </label>
      )}
      {columns.map((column) => {
        const cell = values?.[column.index];
        return (
          <div
            key={column.key}
            role="gridcell"
            className={values && isNumeric(column.kind, cell ?? null) ? "cell right-aligned" : "cell"}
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
      {props.select && <span role="columnheader" aria-label="Selection" />}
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
              title="Drag to resize, double-click to fit"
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
