import { closeCompletion } from "@codemirror/autocomplete";
import { setDiagnostics } from "@codemirror/lint";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { type RefObject, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { type Cell, call, cancel, type Column, failure, type Finished, newJob, type Opened } from "./api";
import { editorSetup } from "./editor";
import type { ExportSource } from "./ExportDialog";
import { count, duration, isWhole } from "./format";
import { Grid, type GridColumn, type Row } from "./Grid";
import { modifier } from "./platform";
import { RecordPanel } from "./Record";
import { Button, Spinner, useLatest } from "./ui";
import { defaultWidth } from "./DataView";

interface Result {
  job: string;
  columns: Column[] | null;
  rows: number;
  done: Finished | null;
  error: string | null;
}

export function SqlView(props: {
  file: Opened;
  id: string;
  name: string;
  initial: string;
  /** Runs the query right after opening. */
  autorun: boolean;
  onChange: (sql: string) => void;
  onRan: () => void;
  onSave: (sql: string) => void;
  active: boolean;
  showRecord: boolean;
  onShowRecord: () => void;
  side: HTMLElement | null;
  utc: boolean;
  onUtc: () => void;
  onExport: (format?: "csv" | "json") => void;
  exportSource: RefObject<(() => ExportSource | null) | null>;
}) {
  const { file, id, utc } = props;
  const host = useRef<HTMLDivElement>(null);
  const editor = useRef<EditorView | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [widths, setWidths] = useState<Record<string, number>>({});
  const [current, setCurrent] = useState<number | null>(null);
  const [reveal, setReveal] = useState(0);
  const [now, setNow] = useState(0);
  const started = useRef(0);
  const live = useRef<string | null>(null);
  /** The query that loads the full values of a row. */
  const recordJob = useRef<string | null>(null);
  const stopRecord = () => {
    if (recordJob.current) cancel(recordJob.current);
    recordJob.current = null;
  };

  const running = result && !result.done && !result.error ? result.job : null;

  const run = useLatest(async () => {
    const view = editor.current;
    if (!view || live.current) return;
    const { from, to, empty } = view.state.selection.main;
    const all = empty || !view.state.sliceDoc(from, to).trim();
    const sql = all ? view.state.doc.toString() : view.state.sliceDoc(from, to);
    if (!sql.trim()) return;
    const job = newJob();
    live.current = job;
    started.current = performance.now();
    setNow(started.current);
    closeCompletion(view);
    stopRecord();
    view.dispatch(setDiagnostics(view.state, []));
    setCurrent(null);
    setResult({ job, columns: null, rows: 0, done: null, error: null });
    const update = (change: Partial<Result>) =>
      setResult((old) => (old?.job === job ? { ...old, ...change } : old));
    try {
      const done = await call<Finished>(
        { cmd: "run_sql", session: file.session, tab: id, job, sql },
        (event: { columns?: Column[]; rows?: number }) => update(event),
      );
      update({ done, rows: done.rows, columns: done.columns ?? [] });
    } catch (e) {
      const { message, offset, cancelled } = failure(e);
      update({ error: cancelled ? "Query cancelled." : message });
      if (offset !== undefined) {
        const at = Math.min((all ? 0 : from) + offset, view.state.doc.length);
        const word = /^[\w$]+/.exec(view.state.sliceDoc(at, at + 100))?.[0].length ?? 1;
        const end = Math.min(at + word, view.state.doc.length);
        view.dispatch(
          setDiagnostics(view.state, [{ from: Math.min(at, end), to: end, severity: "error", message }]),
          { effects: EditorView.scrollIntoView(at) },
        );
      }
    } finally {
      live.current = null;
      props.onRan();
    }
  });

  const changed = useLatest(props.onChange);
  useEffect(() => {
    if (!host.current) return;
    const view = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: props.initial,
        extensions: editorSetup(
          file.entities,
          () => void run.current(),
          (text) => changed.current(text),
        ),
      }),
    });
    editor.current = view;
    if (props.autorun) void run.current();
    return () => {
      view.destroy();
      if (live.current) cancel(live.current);
      stopRecord();
      void call({ cmd: "close_tab", session: file.session, tab: id }).catch(() => {});
    };
  }, []);
  useEffect(() => {
    if (props.active) editor.current?.focus();
  }, [props.active]);
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setNow(performance.now()), 200);
    return () => clearInterval(timer);
  }, [running]);

  const columns = useMemo(
    () =>
      (result?.columns ?? []).map((c, i): GridColumn => {
        const key = `${i}/${c.name}`;
        return { key, name: c.name, kind: c.kind, width: widths[key] ?? defaultWidth(c), index: i };
      }),
    [result?.columns, widths],
  );
  const rows = result?.rows ?? 0;
  const job = result?.job ?? "";
  const known = useRef(new Map<number, Row>());
  const fetchRows = useCallback(
    (start: number, end: number) => call<Row[]>({ cmd: "sql_rows", session: file.session, tab: id, start, end }),
    [file.session, id],
  );
  const choose = useCallback(
    (index: number, row: Row | undefined) => {
      known.current = new Map(row ? [[index, row]] : []);
      setCurrent(index);
      props.onShowRecord();
    },
    [props.onShowRecord],
  );
  const load = async (): Promise<Cell[]> => {
    stopRecord();
    if (current === null) return [];
    const row = known.current.get(current) ?? (await fetchRows(current, current + 1))[0] ?? [];
    // Only shortened values need the query to run again.
    if (row.every(isWhole) && row.every((cell) => typeof cell !== "string" || cell.length < 300)) return row;
    recordJob.current = newJob();
    return call<Cell[]>({ cmd: "sql_record", session: file.session, tab: id, job: recordJob.current, row: current });
  };
  const step = (by: number) => {
    if (current === null || !rows) return;
    setCurrent(Math.max(0, Math.min(rows - 1, current + by)));
    setReveal((n) => n + 1);
  };
  const closeRecord = () => {
    stopRecord();
    setCurrent(null);
  };

  const canExport = !!result?.columns?.length && !result.error;
  useEffect(() => {
    if (!props.active) return;
    const source = () =>
      canExport && result?.columns
        ? {
            title: "query result",
            name: props.name,
            session: file.session,
            from: { tab: id },
            columns: result.columns,
            visible: result.columns.map((_, i) => i),
            rows,
            running: !!running,
            filtered: false,
            cut: result.done?.cut,
            selected: [],
          }
        : null;
    props.exportSource.current = source;
    return () => {
      if (props.exportSource.current === source) props.exportSource.current = null;
    };
  });

  return (
    <section className="pane" data-off={!props.active || undefined} aria-label={props.name}>
      <div className="editor" ref={host} />
      <div className="bar">
        {running ? (
          <Button icon="x" onClick={() => cancel(running)}>
            Cancel
          </Button>
        ) : (
          <Button icon="play" primary onClick={() => void run.current()} title={`Run (${modifier}Enter)`}>
            Run
          </Button>
        )}
        <Button icon="star" onClick={() => props.onSave(editor.current?.state.doc.toString() ?? "")}>
          Save
        </Button>
        <span className="grow" />
        <Button icon="out" disabled={!canExport || !!running} onClick={() => props.onExport()}>
          Export
        </Button>
      </div>
      <div className="body line">
        {result?.columns && !result.error && (
          <Grid
            source={job}
            total={rows}
            fetchRows={fetchRows}
            columns={columns}
            utc={utc}
            current={current}
            onCurrent={choose}
            reveal={reveal}
            onResize={(key, width) => setWidths((old) => ({ ...old, [key]: width }))}
          />
        )}
        {!result && <div className="cover empty">Write a query and run it, or open one from History.</div>}
        {result?.error && (
          <div className="cover empty err" role="alert">
            {result.error}
          </div>
        )}
        {result?.done?.rows === 0 && <div className="cover empty">The query returned no rows.</div>}
      </div>
      <div className="foot">
        {running ? (
          <>
            <Spinner />
            <span>
              Running, {duration(Math.max(0, now - started.current))}
              {rows > 0 && `, ${count(rows)} rows so far`}
            </span>
          </>
        ) : result?.done ? (
          <>
            <span>
              {result.done.cut ? `First ${count(rows)} rows. Export to get all.` : `${count(rows)} rows`}
            </span>
            <span>{duration(result.done.ms)}</span>
            {result.done.slow && (
              <span title="A column was too large for a lookup index, so every row needed a scan.">Slow join</span>
            )}
          </>
        ) : (
          <span>Read-only</span>
        )}
        <span className="grow" />
        <button type="button" title="Switch time zone" onClick={props.onUtc}>
          {utc ? "UTC" : "Local time"}
        </button>
      </div>
      {props.active &&
        props.showRecord &&
        current !== null &&
        current < rows &&
        result?.columns &&
        props.side &&
        createPortal(
          <RecordPanel
            title={`Row ${count(current + 1)}`}
            source={`${job}/${current}`}
            load={load}
            columns={result.columns}
            utc={utc}
            onStep={step}
            onClose={closeRecord}
          />,
          props.side,
        )}
    </section>
  );
}
