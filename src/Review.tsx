import { useEffect, useRef, useState } from "react";
import { call, cancel, type Cell, failure, newJob, type Opened } from "./api";
import { CellView } from "./Cell";
import { type Change, drop, type Edits, tally, toRequest } from "./edits";
import { fileName } from "./format";
import { t } from "./i18n";
import { translateError } from "./i18n/errors";
import { chooseTarget } from "./platform";
import { Button, Choice, Dialog, IconButton, report, Spinner, toast, useLoaded } from "./ui";

/** Changes that are drawn. All of them are checked and written. */
const SHOWN = 200;

type Warning =
  | { kind: "references"; entity: string; column: string; count: number }
  | { kind: "missing_target"; column: string; id: string }
  | { kind: "empty_fields"; count: number };

interface Checked {
  key: string;
  problem: { column: number | null; message: string } | null;
  cells: { column: number; before: Cell; after: Cell }[];
  warnings: Warning[];
}

interface Applied {
  inUse?: { pid: number | null; name: string | null };
  conflicts?: string[];
  path?: string;
  verified?: boolean;
  opened?: Opened;
}

function describe(warning: Warning): string {
  switch (warning.kind) {
    case "references":
      return t.warnReferences(warning.count, warning.entity, warning.column);
    case "missing_target":
      return t.warnTarget(warning.column, warning.id);
    case "empty_fields":
      return t.warnEmpty(warning.count);
  }
}

/** Shows what will be written, and writes it. */
export function ReviewDialog(props: {
  file: Opened;
  edits: Edits;
  onEdits: (edits: Edits) => void;
  utc: boolean;
  /** The file was changed. */
  onApplied: (opened: Opened | null) => void;
  onReload: () => void;
  onOpenCopy: (path: string) => void;
  onLibrary: () => void;
  onClose: () => void;
}) {
  const { file, edits, utc } = props;
  const [target, setTarget] = useState<"this" | "copy">("this");
  const [work, setWork] = useState<{ job: string; done: number } | null>(null);
  const [error, setError] = useState<{ message: string; key?: string } | null>(null);
  const [user, setUser] = useState<string | null>(null);
  const [conflicts, setConflicts] = useState<Set<string>>(new Set());
  const running = useRef<string | null>(null);

  const { value: checked, error: failed, loading } = useLoaded(async () => {
    const changes = toRequest(edits, file);
    return call<Checked[]>({ cmd: "check_changes", session: file.session, job: newJob(), changes });
  }, [edits, file.session]);
  const answers = new Map(checked?.map((answer) => [answer.key, answer]));
  const problems = checked?.filter((answer) => answer.problem).length ?? 0;

  useEffect(() => () => void (running.current && cancel(running.current)), []);

  const apply = async (force: boolean) => {
    let path: string | null = null;
    if (target === "copy") {
      path = await chooseTarget("data-edited.mdb").catch(() => null);
      if (!path) return;
    }
    const job = newJob();
    running.current = job;
    setWork({ job, done: 0 });
    setError(null);
    setUser(null);
    try {
      const answer = await call<Applied>(
        {
          cmd: "apply_changes",
          session: file.session,
          job,
          changes: toRequest(edits, file),
          target: path ? { copy: path } : "this",
          force,
        },
        (event: { done: number }) => setWork({ job, done: event.done }),
      );
      if (answer.inUse) return setUser(answer.inUse.name ?? t.anotherProgram);
      if (answer.conflicts) return setConflicts(new Set(answer.conflicts));
      const saved = answer.path ?? "";
      if (path) {
        props.onClose();
        return toast(t.savedCopy(fileName(saved)), { label: t.openCopy, run: () => props.onOpenCopy(saved) });
      }
      props.onApplied(answer.opened ?? null);
      if (answer.verified === false) report({ message: t.notVerified });
      else toast(t.applied(edits.length));
    } catch (e) {
      const { message, cancelled, change } = failure(e);
      if (cancelled) return;
      // Without a library, the dialog that explains it helps more than the message.
      if (message === translateError("Choose an ObjectBox library first.")) return props.onLibrary();
      setError({ message, key: change });
    } finally {
      running.current = null;
      setWork(null);
    }
  };

  const change = (next: Edits) => {
    props.onEdits(next);
    setError(null);
    setConflicts(new Set());
    if (!next.length) props.onClose();
  };
  const { deleted } = tally(edits);

  return (
    <Dialog label={t.reviewTitle} className="review" onClose={() => !work && props.onClose()}>
      <header>
        <h2 className="grow cut">{t.reviewTitle}</h2>
        {loading && <Spinner />}
        <IconButton icon="x" title={t.close} disabled={!!work} onClick={props.onClose} />
      </header>
      <div className="changes" tabIndex={0} aria-label={t.reviewTitle}>
        {edits.slice(0, SHOWN).map((one) => (
          <ChangeItem
            key={one.key}
            change={one}
            file={file}
            answer={answers.get(one.key)}
            conflict={conflicts.has(one.key)}
            failure={error?.key === one.key ? error.message : null}
            utc={utc}
            onRemove={() => change(drop(edits, one.key))}
          />
        ))}
        {edits.length > SHOWN && <p className="dim">{t.moreChanges(edits.length - SHOWN)}</p>}
      </div>
      <fieldset className="opts" disabled={!!work}>
        <span>{t.writeTo}</span>
        <div>
          <Choice
            label={t.writeTo}
            value={target}
            options={[
              ["this", t.thisFile],
              ["copy", t.aCopy],
            ]}
            onChange={(next) => {
              setTarget(next);
              setUser(null);
              setError(null);
            }}
          />
        </div>
      </fieldset>
      {target === "this" && !user && !conflicts.size && !error && <p className="note dim">{t.backupNote}</p>}
      {(error || failed) && (
        <p className="note err" role="alert">
          {error?.message ?? failed}
        </p>
      )}
      {user && (
        <div className="note" role="alert">
          <b>{t.inUse(user)}</b>
          <p className="dim">{t.inUseHint}</p>
        </div>
      )}
      {conflicts.size > 0 && (
        <p className="note err" role="alert">
          {t.conflicts(conflicts.size)}
        </p>
      )}
      <footer>
        {work ? (
          <>
            <Spinner />
            <span className="grow dim">{work.done ? t.part(String(work.done), String(edits.length)) : t.working}</span>
            <Button onClick={() => cancel(work.job)}>{t.cancel}</Button>
          </>
        ) : (
          <>
            <span className="grow" />
            {conflicts.size > 0 && (
              <Button
                icon="refresh"
                onClick={() => {
                  setConflicts(new Set());
                  props.onReload();
                }}
              >
                {t.reloadFile}
              </Button>
            )}
            {user ? (
              <Button onClick={() => void apply(true)}>{t.applyAnyway}</Button>
            ) : (
              <Button
                primary={!deleted}
                danger={deleted > 0}
                disabled={loading || !!failed || problems > 0 || conflicts.size > 0}
                onClick={() => void apply(false)}
              >
                {t.applyChanges(edits.length)}
              </Button>
            )}
          </>
        )}
      </footer>
    </Dialog>
  );
}

function ChangeItem(props: {
  change: Change;
  file: Opened;
  answer: Checked | undefined;
  conflict: boolean;
  failure: string | null;
  utc: boolean;
  onRemove: () => void;
}) {
  const { change, file, answer } = props;
  const columns = file.entities.find((e) => e.name === change.entity)?.columns ?? [];
  const kind = { insert: t.badgeNew, update: t.badgeChanged, delete: t.badgeDeleted }[change.action];
  const problem = answer?.problem;
  return (
    <section className={`change ${change.action}`}>
      <h3>
        <span className="badge">{kind}</span>
        <span className="grow cut">
          {change.entity} {change.id ?? ""}
        </span>
        <IconButton icon="x" title={t.removeChange} onClick={props.onRemove} />
      </h3>
      {answer?.cells.map(({ column, before, after }) => (
        <div className="diff" key={column}>
          <span className="dim cut">{columns[column]?.name}</span>
          <span className="values">
            {change.action !== "insert" && (
              <span className="old">
                <CellView kind={columns[column]?.kind ?? null} cell={before} utc={props.utc} />
              </span>
            )}
            {change.action === "update" && <span aria-hidden="true"> → </span>}
            {change.action !== "delete" && <CellView kind={columns[column]?.kind ?? null} cell={after} utc={props.utc} />}
          </span>
        </div>
      ))}
      {answer?.warnings.map((warning) => (
        <p className="warn" key={JSON.stringify(warning)}>
          {describe(warning)}
        </p>
      ))}
      {problem && (
        <p className="err">
          {problem.column !== null && `${columns[problem.column]?.name ?? ""}: `}
          {translateError(problem.message)}
        </p>
      )}
      {props.failure && <p className="err">{props.failure}</p>}
      {props.conflict && <p className="err">{t.conflict}</p>}
    </section>
  );
}
