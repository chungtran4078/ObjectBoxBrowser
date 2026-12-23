import { useEffect, useRef, useState } from "react";
import { call, cancel, type Column, type ExportOptions, failure, newJob } from "./api";
import { bytes, count, fileName, plural } from "./format";
import { chooseTarget, copyText, reveal } from "./platform";
import { Button, Choice, Dialog, IconButton, Spinner, toast } from "./ui";

export interface ExportSource {
  title: string;
  /** File name without extension. */
  name: string;
  session: number;
  from: { grid: string } | { tab: string };
  columns: Column[];
  /** Positions of the visible columns in display order. */
  visible: number[];
  /** For a query, the rows in memory. */
  rows: number;
  running: boolean;
  filtered: boolean;
  /** More rows exist than are shown. */
  cut?: boolean;
  selected: string[];
}

/** What the dialog remembers. */
export interface ExportChoices {
  format: "csv" | "json";
  lines: boolean;
  visibleOnly: boolean;
  isoDates: boolean;
  separator: string;
  header: boolean;
  bom: boolean;
  expandJson: boolean;
}

export const DEFAULTS: ExportChoices = {
  format: "csv",
  lines: false,
  visibleOnly: true,
  isoDates: true,
  separator: ",",
  header: true,
  bom: true,
  expandJson: true,
};

export function ExportDialog(props: {
  source: ExportSource;
  choices: ExportChoices;
  onChoices: (choices: ExportChoices) => void;
  onClose: () => void;
}) {
  const { source, choices } = props;
  const [onlySelected, setOnlySelected] = useState(source.selected.length > 0);
  const [preview, setPreview] = useState("");
  const [error, setError] = useState("");
  const [work, setWork] = useState<{ job: string; rows: number; total: number | null } | null>(null);
  const set = (change: Partial<ExportChoices>) => props.onChoices({ ...choices, ...change });

  const options: ExportOptions = {
    format: choices.format === "csv" ? "csv" : choices.lines ? "json_lines" : "json",
    columns: choices.visibleOnly ? source.visible : null,
    isoDates: choices.isoDates,
    separator: choices.separator,
    header: choices.header,
    bom: choices.bom,
    expandJson: choices.expandJson,
  };
  const request = (job: string, target: unknown) => ({
    cmd: "export",
    session: source.session,
    job,
    from: source.from,
    only: onlySelected ? source.selected : null,
    options,
    target,
  });

  const previewKey = JSON.stringify([options, onlySelected]);
  useEffect(() => {
    const job = newJob();
    let live = true;
    call<string>(request(job, "preview")).then(
      (text) => {
        if (!live) return;
        setPreview(text);
        setError("");
      },
      (e) => live && !failure(e).cancelled && setError(failure(e).message),
    );
    return () => {
      live = false;
      cancel(job);
    };
  }, [previewKey]);

  const running = useRef<string | null>(null);
  useEffect(() => () => void (running.current && cancel(running.current)), []);

  const run = async <T,>(target: unknown): Promise<T | null> => {
    const job = newJob();
    running.current = job;
    setError("");
    setWork({ job, rows: 0, total: null });
    try {
      return await call<T>(request(job, target), (e: { rows: number; total: number | null }) =>
        setWork({ job, rows: e.rows, total: e.total }),
      );
    } catch (e) {
      if (!failure(e).cancelled) setError(failure(e).message);
      return null;
    } finally {
      running.current = null;
      setWork(null);
    }
  };

  const extension = options.format === "csv" ? "csv" : options.format === "json" ? "json" : "jsonl";
  const name = `${source.name.replace(/[/\\:*?"<>|]/g, "_")}.${extension}`;
  const save = async () => {
    const path = await chooseTarget(name).catch(() => null);
    if (!path) return;
    const done = await run<{ rows: number; bytes: number }>({ file: path });
    if (!done) return;
    props.onClose();
    toast(`Exported ${plural(done.rows, "row")} to ${fileName(path)}, ${bytes(done.bytes)}`, {
      label: "Show file",
      run: () => void reveal(path).catch(() => {}),
    });
  };
  const copy = async () => {
    const text = await run<string>("text");
    if (text === null) return;
    try {
      await copyText(text);
      props.onClose();
      toast(`Copied as ${choices.format.toUpperCase()}, ${bytes(new Blob([text]).size)}`);
    } catch (e) {
      setError(failure(e).message);
    }
  };

  const rows = onlySelected ? source.selected.length : source.rows;
  const isQuery = "tab" in source.from;
  const rowText = isQuery && (source.cut || source.running) ? "all rows" : plural(rows, "row");
  return (
    <Dialog label="Export" onClose={props.onClose}>
      <header>
        <h2 className="grow cut">Export {source.title}</h2>
        <IconButton icon="x" title="Close" onClick={props.onClose} />
      </header>
      <fieldset className="opts" disabled={!!work}>
        <span>Format</span>
        <div>
          <Choice
            label="Format"
            value={choices.format}
            options={[
              ["csv", "CSV"],
              ["json", "JSON"],
            ]}
            onChange={(format) => set({ format })}
          />
        </div>
        {!isQuery && (
          <>
            <span>Rows</span>
            <div>
              <Choice
                label="Rows"
                value={onlySelected}
                options={[
                  [false, `${source.filtered ? "Filtered" : "All"} (${count(source.rows)})`],
                  ...(source.selected.length
                    ? [[true, `Selected (${count(source.selected.length)})`] as [boolean, string]]
                    : []),
                ]}
                onChange={setOnlySelected}
              />
            </div>
            <span>Columns</span>
            <div>
              <Choice
                label="Columns"
                value={choices.visibleOnly}
                options={[
                  [true, `Visible (${source.visible.length})`],
                  [false, `All (${source.columns.length})`],
                ]}
                onChange={(visibleOnly) => set({ visibleOnly })}
              />
            </div>
          </>
        )}
        <span>Dates</span>
        <div>
          <Choice
            label="Dates"
            value={choices.isoDates}
            options={[
              [true, "ISO 8601, UTC"],
              [false, "Number"],
            ]}
            onChange={(isoDates) => set({ isoDates })}
          />
        </div>
        {choices.format === "csv" ? (
          <>
            <span>Separator</span>
            <div>
              <Choice
                label="Separator"
                value={choices.separator}
                options={[
                  [",", "Comma"],
                  [";", "Semicolon"],
                  ["\t", "Tab"],
                ]}
                onChange={(separator) => set({ separator })}
              />
            </div>
            <span>Options</span>
            <div>
              <label>
                <input type="checkbox" checked={choices.header} onChange={(e) => set({ header: e.target.checked })} />
                Column names in first row
              </label>
              <label>
                <input type="checkbox" checked={choices.bom} onChange={(e) => set({ bom: e.target.checked })} />
                Excel-friendly encoding
              </label>
            </div>
          </>
        ) : (
          <>
            <span>Structure</span>
            <div>
              <Choice
                label="Structure"
                value={choices.lines}
                options={[
                  [false, "One array"],
                  [true, "One object per line"],
                ]}
                onChange={(lines) => set({ lines })}
              />
            </div>
            <span>Options</span>
            <div>
              <label>
                <input
                  type="checkbox"
                  checked={choices.expandJson}
                  onChange={(e) => set({ expandJson: e.target.checked })}
                />
                Turn JSON text into objects
              </label>
            </div>
          </>
        )}
      </fieldset>
      <pre className="prev" tabIndex={0} aria-label="Preview">
        {preview.length > 20_000 ? `${preview.slice(0, 20_000)}…` : preview}
      </pre>
      {error && (
        <p className="err note" role="alert">
          {error}
        </p>
      )}
      <footer>
        {work ? (
          <>
            <Spinner />
            <span className="grow dim">
              {work.rows ? `${count(work.rows)}${work.total ? ` of ${count(work.total)}` : ""} rows` : "Working"}
            </span>
            <Button onClick={() => cancel(work.job)}>Cancel</Button>
          </>
        ) : (
          <>
            <span className="dim grow cut">{name}</span>
            <Button icon="copy" onClick={copy}>
              Copy
            </Button>
            <Button primary onClick={save}>
              Export {rowText}
            </Button>
          </>
        )}
      </footer>
    </Dialog>
  );
}
