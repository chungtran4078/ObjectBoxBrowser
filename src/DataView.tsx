import { type ReactNode, type RefObject, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { type Cell, call, cancel, type Column, type Entity, failure, type Finished, newJob, type Opened, type Updated } from "./api";
import {
  type Change,
  drop,
  type Edits,
  find,
  insert,
  MAX_CHANGES,
  remove,
  setValue,
  stored,
  type Target,
  toCell,
  toRequest,
} from "./edits";
import type { ExportSource } from "./ExportDialog";
import { describe, FilterForm } from "./FilterForm";
import { cellDate, count, duration } from "./format";
import { Grid, type GridColumn, type GridMenu, type Row } from "./Grid";
import { t } from "./i18n";
import { Icon, KindIcon } from "./icons";
import { isMac } from "./platform";
import { RecordPanel } from "./Record";
import { conditions, type Filter, type Sort, toSql, toUpdate } from "./sql";
import { type Anchor, Button, IconButton, Popover, report, Spinner, useLatest } from "./ui";
import { ValueForm } from "./ValueForm";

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

/** Most records that are copied at once. */
const MAX_COPIES = 100;
const NO_QUERY: Query = { of: "", job: "", rows: 0, done: null, error: null };
/** How long a click waits for a second one, in ms, before the record panel opens. */
const DOUBLE_CLICK = 300;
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
  /** The entity that was read, as `file.session` and `index`. */
  of: string;
  job: string;
  rows: number;
  done: Finished | null;
  error: string | null;
}

type Shown =
  | "filter"
  | "columns"
  | { head: string }
  | { filter: Filter; index: number }
  /** The records that a right-click is about, and the column under the mouse. */
  | { menu: string[]; row: string; column: string | undefined }
  /** `original` is what the file contains, in the form of `Change.set`. */
  | { edit: Column; target: Target; original: string | null | undefined }
  /** One value for all of these records. It starts with that of the record under the mouse. */
  | { editAll: string[]; column: Column; value: string | null };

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
  /** Opens an UPDATE without running it. */
  onUpdate: (sql: string, name: string, cursor: number) => void;
  onExport: (format?: "csv" | "json") => void;
  exportSource: RefObject<(() => ExportSource | null) | null>;
  /** Null while the file is only viewed. */
  edits: Edits | null;
  onEdits: (change: (old: Edits) => Edits) => void;
  /** Switches editing on. False if that was not possible. */
  onStart: () => Promise<boolean>;
  /** Adds changes of many records. */
  onUpdated: (updated: Updated[]) => Promise<boolean>;
}) {
  const { file, index, view, layout, utc, edits } = props;
  const entity = file.entities[index];
  const canEdit = !!edits && !entity.locked;
  /** The new record in the side panel. */
  const [fresh, setFresh] = useState<string | null>(null);
  const mine = useMemo(() => edits?.filter((c) => c.entity === entity.name) ?? [], [edits, entity.name]);
  const changes = useMemo(() => new Map(mine.filter((c) => c.id && c.action !== "insert").map((c) => [c.id as string, c])), [mine]);
  const added = mine.filter((c) => c.action === "insert");
  const freshChange = added.find((c) => c.key === fresh);
  const [query, setQuery] = useState<Query>(NO_QUERY);
  const [current, setCurrent] = useState<number | null>(null);
  /** Whether the panel shows the current record. */
  const [open, setOpen] = useState(false);
  const opening = useRef(0);
  useEffect(() => () => clearTimeout(opening.current), []);
  const [reveal, setReveal] = useState(0);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [anchor, setAnchor] = useState<Anchor<Shown> | null>(null);
  const lastSelected = useRef<number | null>(null);
  // A form belongs to a cell of the entity that was shown.
  useEffect(() => setAnchor(null), [index]);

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
  const shownEntity = `${file.session}/${index}`;
  useEffect(() => {
    setSelected(new Set());
    lastSelected.current = null;
  }, [file.session, index, conditionsKey]);

  useEffect(() => {
    const job = newJob();
    const at = (name: string) => entity.columns.findIndex((c) => c.name === name);
    let live = true;
    const update = (change: Partial<Query>) => live && setQuery((old) => ({ ...old, ...change }));
    setQuery({ ...NO_QUERY, of: shownEntity, job });
    setCurrent(null);
    setOpen(false);
    clearTimeout(opening.current);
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

  // For a moment, the rows are still those of the entity before. A click would hit another record.
  const { job, rows, done, error } = query.of === shownEntity ? query : NO_QUERY;
  const running = !done && !error;
  const fetchRows = useCallback(
    (start: number, end: number) => call<Row[]>({ cmd: "grid_rows", session: file.session, job, start, end }),
    [file.session, job],
  );

  const onChoose = useLatest((at: number) => {
    const show = () => {
      setOpen(true);
      props.onShowRecord();
    };
    clearTimeout(opening.current);
    setCurrent(at);
    // The panel can cover the cell. The second half of a double-click would then miss it.
    if (open || freshChange) show();
    else opening.current = window.setTimeout(show, DOUBLE_CLICK);
    setFresh(null);
  });
  const choose = useCallback((at: number) => onChoose.current(at), [onChoose]);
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

  const editField = useLatest((at: HTMLElement, column: Column, target: Target, original: string | null | undefined) =>
    setAnchor({ at, show: { edit: column, target, original } }),
  );
  /** Tells the user why nothing can be changed. */
  const isLocked = () => {
    if (entity.locked) report({ message: entity.locked === "sync" ? t.lockedSync : t.lockedTime });
    return !!entity.locked;
  };
  const onEditCell = useLatest(async (row: Row, name: string, at: HTMLElement) => {
    if (isLocked()) return;
    const column = entity.columns.find((c) => c.name === name);
    const id = row[0] as string;
    if (!column || changes.get(id)?.action === "delete") return;
    const canChange = column.editable && !column.id && !entity.fixed;
    // The form at the cell is enough.
    if (canChange) clearTimeout(opening.current);
    if (!edits) {
      // Any cell switches editing on, because records can be added and deleted then.
      if (!(await props.onStart()) || !canChange) return;
    } else if (!canChange) {
      return report({ message: entity.fixed ? t.onlyDelete : t.cannotEdit(name) });
    }
    try {
      // The grid only has the beginning of long values.
      const values = await call<Cell[]>({ cmd: "record", session: file.session, entity: index, id });
      const original = stored(column, values[entity.columns.indexOf(column)] ?? null);
      editField.current(at, column, { entity: entity.name, id }, original);
    } catch (e) {
      report(e);
    }
  });
  const editCell = useCallback((...args: [Row, string, HTMLElement]) => void onEditCell.current(...args), [onEditCell]);
  /** Asks the Rust side about one value and returns what is wrong with it. */
  const checkValue = async (column: Column, target: Target, value: string | null) => {
    const old = find(edits ?? [], target);
    const base: Change =
      old?.action === "insert"
        ? { ...old, set: {} }
        : { key: "check", entity: entity.name, action: "update", id: "id" in target ? target.id : null, set: {} };
    const one = column.id ? { ...base, id: value || null } : { ...base, set: { [column.name]: value } };
    type Answer = { problem: { message: string } | null };
    const [answer] = await call<Answer[]>({
      cmd: "check_changes",
      session: file.session,
      job: newJob(),
      changes: toRequest([one], file),
    });
    return answer.problem && failure(answer.problem).message;
  };
  const add = (from: string[] | null) => {
    if (from && from.length > MAX_COPIES) return report({ message: t.tooManyCopies(MAX_COPIES) });
    const next = insert(edits ?? [], entity.name, from);
    if (next.edits.length > MAX_CHANGES) return report({ message: t.tooManyChanges(MAX_CHANGES) });
    props.onEdits(() => next.edits);
    setFresh(next.keys[0]);
    props.onShowRecord();
  };
  const addFirst = useLatest(() => add(null));
  const removeRecords = (ids: string[]) => {
    const next = remove(edits ?? [], entity.name, ids);
    if (next.length > MAX_CHANGES) return report({ message: t.tooManyChanges(MAX_CHANGES) });
    props.onEdits(() => next);
  };

  const removeNow = useLatest(removeRecords);
  /** Also switches editing on. */
  const deleteRecords = async (ids: string[]) => {
    const left = ids.filter((id) => changes.get(id)?.action !== "delete");
    if (!left.length || isLocked()) return;
    if (!edits && !(await props.onStart())) return;
    removeNow.current(left);
    if (ids.length > 1) setSelected(new Set());
  };
  const deleteKey = (row: Row | undefined) => {
    if (selected.size) void deleteRecords([...selected]);
    else if (row?.length && !freshChange) void deleteRecords([row[0] as string]);
  };
  const openMenu = ({ index, row, column, at, point }: GridMenu) => {
    const id = row[0] as string;
    clearTimeout(opening.current);
    setCurrent(index);
    setFresh(null);
    setAnchor({ at, point, show: { menu: selected.has(id) ? [...selected] : [id], row: id, column } });
  };
  /** The column that a menu changes: the one under the mouse if that is possible. */
  const columnFor = (name: string | undefined) => {
    const possible = entity.columns.filter((c) => c.editable && !c.id);
    return possible.find((c) => c.name === name) ?? possible[0];
  };
  /** Tells the user why these records cannot be updated. */
  const cannotUpdate = (ids: string[], column: Column | undefined) => {
    if (isLocked()) return true;
    if (entity.fixed) report({ message: t.onlyDelete });
    else if (ids.length > MAX_CHANGES) report({ message: t.tooManyChanges(MAX_CHANGES) });
    else if (!column) report({ message: t.cannotEdit(entity.name) });
    else return false;
    return true;
  };
  /** The complete value with the pending change. */
  const valueOf = async (id: string, column: Column) => {
    const set = changes.get(id)?.set ?? {};
    if (Object.hasOwn(set, column.name)) return set[column.name];
    const values = await call<Cell[]>({ cmd: "record", session: file.session, entity: index, id });
    return stored(column, values[entity.columns.indexOf(column)] ?? null);
  };
  /** Opens the form with one value for all of these records. */
  const openEditAll = async (ids: string[], id: string, column: Column | undefined, from: Anchor<Shown>) => {
    const left = ids.filter((id) => changes.get(id)?.action !== "delete");
    if (!left.length || cannotUpdate(left, column) || !column) return;
    if (!edits && !(await props.onStart())) return;
    try {
      const value = await valueOf(id, column);
      setAnchor({ at: from.at, point: from.point, show: { editAll: left, column, value } });
    } catch (e) {
      report(e);
    }
  };
  const proposed = useRef<Updated[]>([]);
  /** Opens an UPDATE for these records with the value of one of them. */
  const openUpdate = async (ids: string[], id: string, name: string | undefined) => {
    const column = columnFor(name);
    if (cannotUpdate(ids, column) || !column) return;
    try {
      const value = await valueOf(id, column);
      const date = cellDate(column.kind, toCell(column, value), utc);
      const note = date ? `${date.join(" ")}${utc ? " UTC" : ""}` : "";
      const { sql, cursor } = toUpdate(entity, column, value, ids, note);
      props.onUpdate(sql, entity.name, cursor);
    } catch (e) {
      report(e);
    }
  };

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
        {edits && entity.locked && (
          <span className="tag plain" title={entity.locked === "sync" ? t.lockedSync : t.lockedTime}>
            <Icon name="lock" />
            {t.readOnly}
          </span>
        )}
        <span className="grow" />
        {canEdit && (
          <Button icon="plus" onClick={() => add(null)}>
            {t.addRecord}
          </Button>
        )}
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

      {added.length > 0 && (
        <div className="chips new" role="group" aria-label={t.newRecords}>
          {added.map((change, i) => (
            <span className={`chip${change.key === fresh ? " on" : ""}`} key={change.key}>
              <button
                type="button"
                aria-pressed={change.key === fresh}
                onClick={() => {
                  setFresh(change.key);
                  props.onShowRecord();
                }}
              >
                {t.newRecordNumber(i + 1)} <b>{Object.values(change.set).find((value) => value) ?? ""}</b>
              </button>
              <button
                type="button"
                aria-label={`${t.removeChange}: ${t.newRecordNumber(i + 1)}`}
                title={t.removeChange}
                onClick={() => props.onEdits((old) => drop(old, change.key))}
              >
                <Icon name="x" />
              </button>
            </span>
          ))}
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
          changes={changes}
          onEdit={editCell}
          editing={canEdit}
          onMenu={openMenu}
          onDelete={deleteKey}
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
              <>
                {t.entityHasNoRecords}
                {!edits && !entity.locked && !entity.fixed && (
                  // There is no cell to double-click.
                  <>
                    <br />
                    <Button icon="plus" onClick={() => void props.onStart().then((on) => on && addFirst.current())}>
                      {t.addRecord}
                    </Button>
                  </>
                )}
              </>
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
            {canEdit && (
              <>
                {!entity.fixed && (
                  <button type="button" onClick={() => add([...selected])}>
                    {t.duplicateSelected}
                  </button>
                )}
                <button
                  type="button"
                  className="err"
                  onClick={() => {
                    removeRecords([...selected]);
                    setSelected(new Set());
                  }}
                >
                  {t.deleteSelected}
                </button>
              </>
            )}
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
      {anchor && typeof shown === "object" && "menu" in shown && (
        <Popover at={anchor.at} point={anchor.point} label={t.actions} onClose={close}>
          {shown.menu.length > 1 && (
            <button
              type="button"
              onClick={() => {
                close();
                void openEditAll(shown.menu, shown.row, columnFor(shown.column), anchor);
              }}
            >
              <Icon name="pencil" />
              <span className="grow">{`${t.editSelected} (${count(shown.menu.length)})`}</span>
              <span className="dim cut">{columnFor(shown.column)?.name}</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              close();
              void openUpdate(shown.menu, shown.row, shown.column);
            }}
          >
            <Icon name="sql" />
            {t.updateWithSql}
          </button>
          <hr />
          {shown.menu.length === 1 && changes.get(shown.row)?.action === "delete" ? (
            <button
              type="button"
              onClick={() => {
                close();
                props.onEdits((old) => drop(old, changes.get(shown.row)?.key ?? ""));
              }}
            >
              <Icon name="undo" />
              {t.keepRecord}
            </button>
          ) : (
            <button
              type="button"
              className="err"
              onClick={() => {
                close();
                void deleteRecords(shown.menu);
              }}
            >
              <Icon name="trash" />
              <span className="grow">
                {shown.menu.length === 1 ? t.deleteRecord : `${t.deleteSelected} (${count(shown.menu.length)})`}
              </span>
              <kbd>{isMac ? "⌫" : "Del"}</kbd>
            </button>
          )}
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

      {anchor && typeof shown === "object" && "editAll" in shown && (
        <ValueForm
          at={anchor.at}
          point={anchor.point}
          records={shown.editAll.length}
          column={shown.column}
          value={shown.value}
          utc={utc}
          check={async (value) => {
            proposed.current = await call<Updated[]>({
              cmd: "set_value",
              session: file.session,
              job: newJob(),
              entity: index,
              column: entity.columns.indexOf(shown.column),
              ids: shown.editAll,
              value,
            });
            return null;
          }}
          onClose={close}
          onApply={() => {
            close();
            void props.onUpdated(proposed.current);
          }}
        />
      )}
      {anchor && typeof shown === "object" && "edit" in shown && edits && (
        <ValueForm
          key={shown.edit.name}
          at={anchor.at}
          column={shown.edit}
          value={(() => {
            const change = find(edits, shown.target);
            if (shown.edit.id) return change?.id ?? null;
            return change && Object.hasOwn(change.set, shown.edit.name)
              ? change.set[shown.edit.name]
              : (shown.original ?? null);
          })()}
          utc={utc}
          check={(value) => checkValue(shown.edit, shown.target, value)}
          onClose={close}
          onApply={(value) => {
            const { edit: column, target, original } = shown;
            close();
            props.onEdits((old) => {
              const change = find(old, target);
              if (column.id && change) return old.map((c) => (c === change ? { ...c, id: value?.trim() || null } : c));
              return setValue(old, target, column.name, value, original);
            });
          }}
        />
      )}

      {props.active &&
        props.showRecord &&
        freshChange &&
        props.side &&
        createPortal(
          <RecordPanel
            title={() => t.newRecordNumber(added.indexOf(freshChange) + 1)}
            source={`new/${freshChange.key}`}
            load={async () => {
              if (!freshChange.from) return { id: "", values: entity.columns.map(() => null) };
              const request = { cmd: "record", session: file.session, entity: index, id: freshChange.from };
              const values = await call<Cell[]>(request);
              return { id: "", values: values.map((value, i) => (entity.columns[i].id ? null : value)) };
            }}
            columns={entity.columns}
            utc={utc}
            onClose={() => setFresh(null)}
            change={() =>
              // Shown like a field, although it is not one.
              freshChange.id === null
                ? freshChange
                : {
                    ...freshChange,
                    set: { ...freshChange.set, [entity.columns.find((c) => c.id)?.name ?? ""]: freshChange.id },
                  }
            }
            onEdit={(_, column) =>
              column.editable
                ? (at, cell) => editField.current(at, column, { key: freshChange.key }, stored(column, cell))
                : undefined
            }
          />,
          props.side,
        )}
      {props.active &&
        props.showRecord &&
        !freshChange &&
        open &&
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
            onClose={() => {
              setOpen(false);
              setCurrent(null);
            }}
            changes={changes}
            actions={
              canEdit
                ? (id) => {
                    const change = changes.get(id);
                    return change?.action === "delete" ? (
                      <IconButton
                        icon="undo"
                        title={t.keepRecord}
                        onClick={() => props.onEdits((old) => drop(old, change.key))}
                      />
                    ) : (
                      <>
                        {!entity.fixed && <IconButton icon="plus" title={t.duplicateRecord} onClick={() => add([id])} />}
                        <IconButton icon="trash" title={t.deleteRecord} onClick={() => removeRecords([id])} />
                      </>
                    );
                  }
                : undefined
            }
            onEdit={
              canEdit && !entity.fixed
                ? (id, column) =>
                    column.editable && !column.id
                      ? (at, cell) => editField.current(at, column, { entity: entity.name, id }, stored(column, cell))
                      : undefined
                : undefined
            }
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
  changes: Map<string, Change>;
  actions?: (id: string) => ReactNode;
  onEdit?: (id: string, column: Column) => ((at: HTMLElement, cell: Cell) => void) | undefined;
}) {
  const { file, index, job, row, columns, onEdit } = props;
  // One value for both, so that the buttons never act on another record than the one shown.
  const load = async () => {
    const session = file.session;
    const [found] = await call<string[]>({ cmd: "grid_ids", session, job, start: row, end: row + 1 });
    const values = await call<Cell[]>({ cmd: "record", session, entity: index, id: found });
    return { id: found, values };
  };
  return (
    <RecordPanel
      title={t.recordId}
      source={`${job}/${row}`}
      load={load}
      columns={columns}
      utc={props.utc}
      onStep={props.onStep}
      onClose={props.onClose}
      change={(id) => props.changes.get(id)}
      actions={props.actions}
      onEdit={onEdit}
    />
  );
}

