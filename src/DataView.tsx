import { type RefObject, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { type Cell, call, cancel, type Column, type Entity, failure, type Finished, newJob, type Opened } from "./api";
import type { ExportSource } from "./ExportDialog";
import { describe, FilterForm } from "./FilterForm";
import { count, duration } from "./format";
import { Grid, type GridColumn, type Row } from "./Grid";
import { t } from "./i18n";
import { Icon, KindIcon } from "./icons";
import { RecordPanel } from "./Record";
import { conditions, type Filter, type Sort, toSql } from "./sql";
import { type Anchor, Button, Popover, report, Spinner, useLatest } from "./ui";

export interface View {
  filters: Filter[];
  sort: Sort | null;
}

/** How the columns of an entity are arranged. */
export interface Layout {
  order?: string[];
  hidden?: string[];
  widths?: Record<string, number>;
}

/** Most rows that one Shift-click selects. */
const MAX_RANGE = 100_000;

export function defaultWidth(column: Column): number {
  if (column.kind === "number") return column.id ? 84 : 120;
  if (column.kind === "bool") return 96;
  if (column.kind === "date") return 190;
  if (column.kind === "datenano") return 250;
  if (/uuid|guid/i.test(column.name)) return 290;
  return Math.max(180, Math.min(260, column.name.length * 9 + 60));
}

function arrange(entity: Entity, layout: Layout): Column[] {
  const place = new Map(layout.order?.map((name, i) => [name, i]));
  // Columns that are new since the layout was saved go to the end.
  return entity.columns
    .map((column, i) => ({ column, at: place.get(column.name) ?? (place.size ? place.size + i : i) }))
    .sort((a, b) => a.at - b.at)
    .map(({ column }) => column);
}

interface Query {
  job: string;
  rows: number;
  done: Finished | null;
  error: string | null;
}

type Shown = "filter" | "columns" | { head: string } | { filter: Filter; index: number };

export function DataView(props: {
  file: Opened;
  index: number;
  total: number | undefined;
  damaged: string | undefined;
  view: View;
  onView: (view: View) => void;
  layout: Layout;
  onLayout: (layout: Layout) => void;
  active: boolean;
  showRecord: boolean;
  onShowRecord: () => void;
  side: HTMLElement | null;
  utc: boolean;
  onUtc: () => void;
  onSql: (sql: string, name: string) => void;
  onExport: (format?: "csv" | "json") => void;
  exportSource: RefObject<(() => ExportSource | null) | null>;
}) {
  const { file, index, view, layout, utc } = props;
  const entity = file.entities[index];
  const [query, setQuery] = useState<Query>({ job: "", rows: 0, done: null, error: null });
  const [current, setCurrent] = useState<number | null>(null);
  const [reveal, setReveal] = useState(0);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [anchor, setAnchor] = useState<Anchor<Shown> | null>(null);
  const lastSelected = useRef<number | null>(null);

  const arranged = useMemo(() => arrange(entity, layout), [entity, layout]);
  const visible = useMemo(() => arranged.filter((c) => !layout.hidden?.includes(c.name)), [arranged, layout.hidden]);
  const columns = useMemo(
    () =>
      visible.map(
        (c): GridColumn => ({
          key: c.name,
          name: c.name,
          kind: c.kind,
          width: layout.widths?.[c.name] ?? defaultWidth(c),
          index: entity.columns.indexOf(c) + 1,
        }),
      ),
    [visible, layout.widths, entity],
  );

  const conditionsKey = JSON.stringify(view.filters);
  useEffect(() => {
    setSelected(new Set());
    lastSelected.current = null;
  }, [file.session, index, conditionsKey]);

  useEffect(() => {
    const job = newJob();
    const at = (name: string) => entity.columns.findIndex((c) => c.name === name);
    let live = true;
    const update = (change: Partial<Query>) => live && setQuery((old) => ({ ...old, ...change }));
    setQuery({ job, rows: 0, done: null, error: null });
    setCurrent(null);
    lastSelected.current = null;
    call<Finished>(
      {
        cmd: "open_grid",
        session: file.session,
        job,
        entity: index,
        filters: view.filters.map((f) => ({ ...f, column: at(f.column) })),
        sort: view.sort && { ...view.sort, column: at(view.sort.column) },
      },
      (event: { rows: number }) => update({ rows: event.rows }),
    ).then(
      (done) => update({ rows: done.rows, done }),
      (error) => update({ error: failure(error).cancelled ? t.stopped : failure(error).message }),
    );
    return () => {
      live = false;
      cancel(job);
    };
  }, [file.session, index, conditionsKey, view.sort?.column, view.sort?.descending]);

  const { job, rows, done, error } = query;
  const running = !done && !error;
  const fetchRows = useCallback(
    (start: number, end: number) => call<Row[]>({ cmd: "grid_rows", session: file.session, job, start, end }),
    [file.session, job],
  );

  const choose = useCallback(
    (at: number) => {
      setCurrent(at);
      props.onShowRecord();
    },
    [props.onShowRecord],
  );
  const step = (by: number) => {
    if (current === null || !rows) return;
    setCurrent(Math.max(0, Math.min(rows - 1, current + by)));
    setReveal((n) => n + 1);
  };

  const select = useLatest(async (at: number, row: Row, range: boolean) => {
    const id = row[0] as string;
    const adding = !selected.has(id);
    let ids = [id];
    if (range && lastSelected.current !== null) {
      const start = Math.min(at, lastSelected.current);
      const end = Math.min(start + MAX_RANGE, Math.max(at, lastSelected.current) + 1);
      try {
        ids = await call<string[]>({ cmd: "grid_ids", session: file.session, job, start, end });
      } catch (e) {
        return report(e);
      }
    }
    lastSelected.current = at;
    setSelected((old) => {
      const next = new Set(old);
      for (const one of ids) adding ? next.add(one) : next.delete(one);
      return next;
    });
  });
  const onSelect = useCallback((...args: [number, Row, boolean]) => void select.current(...args), [select]);

  useEffect(() => {
    if (!props.active) return;
    const source = () =>
      job && !error
        ? {
            title: entity.name,
            name: entity.name,
            session: file.session,
            from: { grid: job },
            columns: entity.columns,
            visible: visible.map((c) => entity.columns.indexOf(c)),
            rows,
            running,
            filtered: view.filters.length > 0,
            selected: [...selected],
          }
        : null;
    props.exportSource.current = source;
    return () => {
      if (props.exportSource.current === source) props.exportSource.current = null;
    };
  });

  const setFilters = (filters: Filter[]) => props.onView({ ...view, filters });
  const setHidden = (name: string, hide: boolean) => {
    const others = (layout.hidden ?? []).filter((n) => n !== name);
    // At least one column stays.
    if (hide && visible.length <= 1) return;
    props.onLayout({ ...layout, hidden: hide ? [...others, name] : others });
  };
  const move = (name: string, before: string | null) => {
    const order = arranged.map((c) => c.name).filter((n) => n !== name);
    order.splice(before === null ? order.length : order.indexOf(before), 0, name);
    props.onLayout({ ...layout, order });
  };

  const newFilter = (column: Column): Filter => ({
    column: column.name,
    operator: conditions(column)[0].operator,
    value: "",
  });
  const close = () => setAnchor(null);
  const shown = anchor?.show;
  const total = props.total;
  const found = done || rows ? count(rows) : "";

  return (
    <section className="pane" data-off={!props.active || undefined} aria-label={entity.name}>
      <div className="bar">
        <h1 className="cut" title={entity.original}>
          {entity.name}
        </h1>
        <span className="dim">
          {view.filters.length && total !== undefined ? t.part(found || "…", count(total)) : total !== undefined ? count(total) : found}
        </span>
        {running && <Spinner />}
        <span className="grow" />
        <Button icon="filter" onClick={(at) => setAnchor({ at, show: "filter" })}>
          {t.filter}
        </Button>
        <Button icon="cols" onClick={(at) => setAnchor({ at, show: "columns" })}>
          <span className="opt">{t.columns}</span>
        </Button>
        <Button icon="out" primary disabled={!rows || running} onClick={() => props.onExport()}>
          {t.export}
        </Button>
      </div>

      {view.filters.length > 0 && (
        <div className="chips">
          {view.filters.map((filter, i) => {
            const [text, value] = describe(filter, entity.columns.find((c) => c.name === filter.column), utc);
            return (
              <span className="chip" key={JSON.stringify([filter, i])}>
                <button type="button" onClick={(e) => setAnchor({ at: e.currentTarget, show: { filter, index: i } })}>
                  {text} <b>{value}</b>
                </button>
                <button
                  type="button"
                  aria-label={`${t.removeFilter}: ${text} ${value}`}
                  title={t.removeFilter}
                  onClick={() => setFilters(view.filters.filter((_, k) => k !== i))}
                >
                  <Icon name="x" />
                </button>
              </span>
            );
          })}
          <button type="button" className="dim" onClick={() => setFilters([])}>
            {t.clearAll}
          </button>
        </div>
      )}

      <div className="body">
        <Grid
          source={job}
          total={rows}
          fetchRows={fetchRows}
          columns={columns}
          utc={utc}
          current={current}
          onCurrent={choose}
          reveal={reveal}
          sort={view.sort}
          onHeader={(head, at) => setAnchor({ at, show: { head } })}
          onResize={(name, width) => props.onLayout({ ...layout, widths: { ...layout.widths, [name]: width } })}
          onReorder={move}
          selected={selected}
          onSelect={onSelect}
        />
        {error && <div className="cover empty err">{props.damaged ?? error}</div>}
        {done && rows === 0 && (
          <div className="cover empty">
            {view.filters.length ? (
              <>
                {t.noRowsMatch}
                <br />
                <Button onClick={() => setFilters([])}>{t.clearFilters}</Button>
              </>
            ) : (
              t.entityHasNoRecords
            )}
          </div>
        )}
      </div>

      <div className="foot">
        {selected.size > 0 ? (
          <>
            <b>{t.selected(selected.size)}</b>
            <button type="button" onClick={() => props.onExport()}>
              {t.exportSelected}
            </button>
            <button type="button" onClick={() => setSelected(new Set())}>
              {t.clearSelection}
            </button>
          </>
        ) : running ? (
          <>
            <span>{rows ? t.rowsSoFar(rows) : t.reading}</span>
            <button type="button" onClick={() => cancel(job)}>
              {t.stop}
            </button>
          </>
        ) : (
          done && <span>{duration(done.ms)}</span>
        )}
        <span className="grow" />
        <button
          type="button"
          onClick={() =>
            props.onSql(toSql(entity, visible.map((c) => c.name), view.filters, view.sort), entity.name)
          }
        >
          {t.openAsSql}
        </button>
        <button type="button" title={t.switchZone} onClick={props.onUtc}>
          {utc ? "UTC" : t.localTime}
        </button>
      </div>

      {anchor && shown === "filter" && (
        <FilterForm
          at={anchor.at}
          entity={entity}
          utc={utc}
          isNew
          initial={newFilter(entity.columns.find((c) => c.kind === "text") ?? entity.columns[0])}
          onClose={close}
          onApply={(filter) => {
            close();
            setFilters([...view.filters, filter]);
          }}
        />
      )}
      {anchor && typeof shown === "object" && "filter" in shown && (
        <FilterForm
          at={anchor.at}
          entity={entity}
          utc={utc}
          isNew={shown.index < 0}
          initial={shown.filter}
          onClose={close}
          onApply={(filter) => {
            close();
            setFilters(
              shown.index < 0 ? [...view.filters, filter] : view.filters.map((f, i) => (i === shown.index ? filter : f)),
            );
          }}
        />
      )}
      {anchor && shown === "columns" && (
        <Popover at={anchor.at} label={t.columns} onClose={close}>
          {arranged.map((c) => (
            <label key={c.name}>
              <input
                type="checkbox"
                checked={!layout.hidden?.includes(c.name)}
                onChange={(e) => setHidden(c.name, !e.target.checked)}
              />
              <KindIcon kind={c.kind} />
              {c.name}
            </label>
          ))}
          <hr />
          <button type="button" onClick={() => props.onLayout({})}>
            <Icon name="refresh" />
            {t.resetColumns}
          </button>
        </Popover>
      )}
      {anchor && typeof shown === "object" && "head" in shown && (
        <Popover at={anchor.at} label={shown.head} onClose={close}>
          {([false, true] as const).map((descending) => (
            <button
              type="button"
              key={String(descending)}
              className={view.sort?.column === shown.head && view.sort.descending === descending ? "on" : ""}
              onClick={() => {
                close();
                props.onView({ ...view, sort: { column: shown.head, descending } });
              }}
            >
              <Icon name={descending ? "down" : "up"} />
              {descending ? t.sortDescending : t.sortAscending}
            </button>
          ))}
          {view.sort?.column === shown.head && (
            <button
              type="button"
              onClick={() => {
                close();
                props.onView({ ...view, sort: null });
              }}
            >
              <Icon name="x" />
              {t.removeSort}
            </button>
          )}
          <hr />
          <button
            type="button"
            onClick={() => {
              const column = entity.columns.find((c) => c.name === shown.head);
              if (column) setAnchor({ at: anchor.at, show: { filter: newFilter(column), index: -1 } });
            }}
          >
            <Icon name="filter" />
            {t.filterBy(shown.head)}
          </button>
          <button
            type="button"
            disabled={visible.length <= 1}
            onClick={() => {
              close();
              setHidden(shown.head, true);
            }}
          >
            <Icon name="eye" />
            {t.hideColumn}
          </button>
        </Popover>
      )}

      {props.active &&
        props.showRecord &&
        current !== null &&
        current < rows &&
        props.side &&
        createPortal(
          <GridRecord
            file={file}
            index={index}
            job={job}
            row={current}
            columns={entity.columns}
            utc={utc}
            onStep={step}
            onClose={() => setCurrent(null)}
          />,
          props.side,
        )}
    </section>
  );
}

function GridRecord(props: {
  file: Opened;
  index: number;
  job: string;
  row: number;
  columns: Column[];
  utc: boolean;
  onStep: (by: number) => void;
  onClose: () => void;
}) {
  const { file, index, job, row, columns } = props;
  const [id, setId] = useState("");
  const load = async () => {
    const session = file.session;
    const [found] = await call<string[]>({ cmd: "grid_ids", session, job, start: row, end: row + 1 });
    setId(found);
    return call<Cell[]>({ cmd: "record", session, entity: index, id: found });
  };
  return (
    <RecordPanel
      title={t.recordId(id)}
      source={`${job}/${row}`}
      load={load}
      columns={columns}
      utc={props.utc}
      onStep={props.onStep}
      onClose={props.onClose}
    />
  );
}

