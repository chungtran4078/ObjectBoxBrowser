import { type RefObject, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { call, cancel, failure, newJob, type Opened, type QueryEntry } from "./api";
import { DataView, type Layout, type View } from "./DataView";
import type { ExportSource } from "./ExportDialog";
import { count, displayName, shortPath } from "./format";
import { HistoryPanel } from "./History";
import { t } from "./i18n";
import { translateError } from "./i18n/errors";
import { Icon } from "./icons";
import type { Target } from "./Palette";
import { isMac, modifier } from "./platform";
import { SettingsButton } from "./Settings";
import { SqlView } from "./SqlView";
import { Button, IconButton, report, Search, toast, useLatest } from "./ui";

interface Tab {
  id: string;
  name: string;
  sql: string;
  autorun?: boolean;
}

/** What reopening a file restores. */
interface Saved {
  entity?: string;
  /** The open tab, or null for the data. */
  tab?: number | null;
  tabs?: { name: string; sql: string }[];
  views?: Record<string, View>;
}

/** What other parts of the window can ask of the open file. */
export interface WorkspaceActions {
  newTab: () => void;
  toggleHistory: () => void;
  /** Closes the SQL tab in front. False if there is none. */
  closeTab: () => boolean;
  targets: () => Target[];
  openQuery: (query: QueryEntry) => void;
}

const EMPTY: View = { filters: [], sort: null };
let tabs = 0;
const newTab = (sql: string, name: string, autorun = false): Tab => ({ id: `t${++tabs}`, name, sql, autorun });

export function Workspace(props: {
  file: Opened;
  reloading: boolean;
  onReload: () => void;
  onLeave: () => void;
  onPalette: () => void;
  onExport: (format?: "csv" | "json") => void;
  exportSource: RefObject<(() => ExportSource | null) | null>;
  actions: RefObject<WorkspaceActions | null>;
  layouts: Record<string, Layout>;
  onLayout: (entity: string, layout: Layout) => void;
  utc: boolean;
  onUtc: () => void;
  onSettings: (at: HTMLElement) => void;
}) {
  const { file, utc } = props;
  const saved = useRef((file.state ?? {}) as Saved);
  const [entityName, setEntityName] = useState(saved.current.entity);
  const [views, setViews] = useState<Record<string, View>>(saved.current.views ?? {});
  const [open, setOpen] = useState<Tab[]>(() => (saved.current.tabs ?? []).map((tab) => newTab(tab.sql, tab.name)));
  const [front, setFront] = useState<string | null>(() => open[saved.current.tab ?? -1]?.id ?? null);
  const [known, setKnown] = useState(new Map<number, number | string>());
  const [find, setFind] = useState("");
  const [showEmpty, setShowEmpty] = useState(false);
  const [panel, setPanel] = useState<"record" | "history">("record");
  const [ran, setRan] = useState(0);
  const [unnamed, setUnnamed] = useState<number | null>(null);
  const [side, setSide] = useState<HTMLElement | null>(null);

  useEffect(() => {
    const job = newJob();
    const all = new Map<number, number | string>();
    let live = true;
    const show = () => live && setKnown(new Map(all));
    const timer = setInterval(show, 60);
    type Found = { entity: number; count?: number; error?: string };
    const add = (found: Found) => all.set(found.entity, found.count ?? translateError(found.error ?? ""));
    call<Found[]>({ cmd: "count", session: file.session, job }, add)
      .then((found) => found.forEach(add))
      .catch((error) => failure(error).cancelled || report(error))
      .finally(() => {
        clearInterval(timer);
        show();
      });
    return () => {
      live = false;
      clearInterval(timer);
      cancel(job);
    };
  }, [file.session]);

  const sorted = useMemo(
    () => file.entities.map((entity, index) => ({ entity, index })).sort((a, b) => a.entity.name.localeCompare(b.entity.name)),
    [file.entities],
  );
  const isEmpty = (index: number) => file.entities[index].empty;
  const byName = file.entities.findIndex((e) => e.name === entityName);
  // Without a choice, the first entity that has records.
  const chosen =
    byName >= 0
      ? byName
      : (sorted.find(({ entity }) => !entity.empty) ?? sorted[0])?.index ?? -1;
  const entity = file.entities[chosen];
  const wanted = find.trim().toLowerCase();
  const listed = sorted.filter(
    ({ entity, index }) =>
      entity.name.toLowerCase().includes(wanted) && (showEmpty || index === chosen || !isEmpty(index)),
  );
  const hidden = sorted.filter(({ index }) => isEmpty(index) && index !== chosen).length;

  // Columns can disappear when a file is reloaded.
  const view = useMemo((): View => {
    const { filters, sort } = (entity && views[entity.name]) || EMPTY;
    const exists = (name: string) => entity?.columns.some((c) => c.name === name);
    return { filters: filters.filter((f) => exists(f.column)), sort: sort && exists(sort.column) ? sort : null };
  }, [views, entity]);

  const state: Saved = {
    entity: entityName,
    tab: front === null ? null : open.findIndex((tab) => tab.id === front),
    tabs: open.map(({ name, sql }) => ({ name, sql })),
    views: Object.fromEntries(Object.entries(views).filter(([, v]) => v.filters.length || v.sort)),
  };
  const stateText = JSON.stringify(state);
  const latest = useLatest(stateText);
  const stored = useRef(stateText);
  const store = useCallback(() => {
    if (stored.current === latest.current) return;
    stored.current = latest.current;
    const change = { state: JSON.parse(latest.current) };
    call({ cmd: "update_file", path: file.path, change }).catch(() => {});
  }, [file.path, latest]);
  useEffect(() => {
    const timer = setTimeout(store, 500);
    return () => clearTimeout(timer);
  }, [stateText, store]);
  useEffect(() => {
    addEventListener("pagehide", store);
    return () => {
      removeEventListener("pagehide", store);
      store();
    };
  }, [store]);

  const openTab = (sql: string, name?: string, autorun = false) => {
    let number = 1;
    while (open.some((tab) => tab.name === `SQL ${number}`)) number++;
    const tab = newTab(sql, name || `SQL ${number}`, autorun);
    setOpen((old) => [...old, tab]);
    setFront(tab.id);
  };
  const closeTab = (id: string) => {
    const at = open.findIndex((tab) => tab.id === id);
    setOpen(open.filter((tab) => tab.id !== id));
    if (front === id) setFront((open[at + 1] ?? open[at - 1])?.id ?? null);
  };
  const openEntity = (name: string) => {
    setEntityName(name);
    setFront(null);
  };
  const save = async (sql: string) => {
    if (!sql.trim()) return toast(t.writeFirst);
    try {
      const id = await call<number>({ cmd: "save_query", path: file.path, sql });
      setRan((n) => n + 1);
      setPanel("history");
      setUnnamed(id);
      toast(t.savedNameIt);
    } catch (error) {
      report(error);
    }
  };
  const showRecord = useCallback(() => setPanel("record"), []);

  const actions: WorkspaceActions = {
    newTab: () => openTab(""),
    toggleHistory: () => setPanel(panel === "history" ? "record" : "history"),
    closeTab: () => {
      if (front === null) return false;
      closeTab(front);
      return true;
    },
    openQuery: (query) => openTab(query.sql, query.name),
    targets: () =>
      sorted
        .filter(({ index }) => !isEmpty(index))
        .map(({ entity, index }) => ({
          icon: "table",
          text: entity.name,
          hint: typeof known.get(index) === "number" ? t.rows(known.get(index) as number) : t.entity,
          run: () => openEntity(entity.name),
        })),
  };
  useEffect(() => {
    props.actions.current = actions;
  });
  useEffect(() => () => void (props.actions.current = null), [props.actions]);

  const total = chosen >= 0 ? known.get(chosen) : undefined;
  return (
    <>
      <header className="top">
        <button type="button" className="file" title={`${file.path}\n${t.openAnother}`} onClick={props.onLeave}>
          <Icon name="box" />
          <b className="cut">{displayName(file)}</b>
          {file.label && <span className="dim cut opt">{shortPath(file.path)}</span>}
        </button>
        <IconButton icon="refresh" title={`${t.reloadFile} (${modifier}R)`} disabled={props.reloading} onClick={props.onReload} />
        <button type="button" className="seek" onClick={props.onPalette}>
          <Icon name="search" />
          <span className="grow cut">{t.goToHint}</span>
          <kbd>{modifier}K</kbd>
        </button>
        <Button
          icon="clock"
          title={`${t.queryHistory} (${modifier}${isMac ? "Y" : "H"})`}
          on={panel === "history"}
          onClick={actions.toggleHistory}
        >
          {t.history}
        </Button>
        <SettingsButton onClick={props.onSettings} />
      </header>
      <div className="work">
        <nav className="side" aria-label={t.entityList}>
          <Search label={t.searchEntities} value={find} onChange={setFind} />
          <h2>
            <span className="grow">{t.entities(listed.length)}</span>
            {hidden > 0 && (
              <IconButton
                icon={showEmpty ? "all" : "eye"}
                on={showEmpty}
                title={showEmpty ? t.hideEmpty : t.showEmpty(hidden)}
                onClick={() => setShowEmpty(!showEmpty)}
              />
            )}
          </h2>
          <div className="ents">
            {listed.map(({ entity, index }) => {
              const number = known.get(index);
              return (
                <button
                  type="button"
                  key={index}
                  title={entity.original}
                  aria-current={index === chosen && front === null}
                  onClick={() => openEntity(entity.name)}
                >
                  <Icon name="table" />
                  <span className={`grow cut${number === 0 ? " dim" : ""}`}>{entity.name}</span>
                  {typeof number === "string" ? (
                    <span className="err" title={number}>
                      {t.damaged}
                    </span>
                  ) : (
                    <span className="n">{number === undefined ? "" : count(number)}</span>
                  )}
                </button>
              );
            })}
            {!listed.length && (
              <p className="empty">{wanted ? t.noEntityMatches : t.fileHasNoRecords}</p>
            )}
          </div>
        </nav>

        <main className="card main">
          <div className="tabs">
            <div className={`tab${front === null ? " on" : ""}`}>
              <button type="button" aria-pressed={front === null} onClick={() => setFront(null)}>
                <Icon name="table" />
                {t.data}
              </button>
            </div>
            {open.map((tab) => (
              <div className={`tab${front === tab.id ? " on" : ""}`} key={tab.id}>
                <button type="button" aria-pressed={front === tab.id} onClick={() => setFront(tab.id)}>
                  <Icon name="sql" />
                  <span className="cut">{tab.name}</span>
                </button>
                <button type="button" className="x" aria-label={t.closeTab(tab.name)} onClick={() => closeTab(tab.id)}>
                  <Icon name="x" />
                </button>
              </div>
            ))}
            <div className="tab">
              <button type="button" title={`${t.newSqlTab} (${modifier}T)`} onClick={() => openTab("")}>
                <Icon name="plus" />
                SQL
              </button>
            </div>
          </div>
          <div className="panes">
            {entity ? (
              <DataView
                file={file}
                index={chosen}
                total={typeof total === "number" ? total : undefined}
                damaged={typeof total === "string" ? total : undefined}
                view={view}
                onView={(next) => setViews((old) => ({ ...old, [entity.name]: next }))}
                layout={props.layouts[entity.name] ?? {}}
                onLayout={(layout) => props.onLayout(entity.name, layout)}
                active={front === null}
                showRecord={panel === "record"}
                onShowRecord={showRecord}
                side={side}
                utc={utc}
                onUtc={props.onUtc}
                onSql={(sql, name) => openTab(sql, name, true)}
                onExport={props.onExport}
                exportSource={props.exportSource}
              />
            ) : (
              <div className="cover empty">{t.fileHasNoEntities}</div>
            )}
            {open.map((tab) => (
              <SqlView
                key={`${tab.id}/${file.session}`}
                file={file}
                id={tab.id}
                name={tab.name}
                initial={tab.sql}
                autorun={!!tab.autorun}
                onChange={(sql) =>
                  setOpen((old) => old.map((o) => (o.id === tab.id ? { ...o, sql, autorun: false } : o)))
                }
                onRan={() => setRan((n) => n + 1)}
                onSave={save}
                active={front === tab.id}
                showRecord={panel === "record"}
                onShowRecord={showRecord}
                side={side}
                utc={utc}
                onUtc={props.onUtc}
                onExport={props.onExport}
                exportSource={props.exportSource}
              />
            ))}
          </div>
        </main>
        <div className="slot" ref={setSide} />
        {panel === "history" && (
          <HistoryPanel
            path={file.path}
            version={ran}
            unnamed={unnamed}
            onChanged={() => setRan((n) => n + 1)}
            onOpen={(entry: QueryEntry, run) => openTab(entry.sql, entry.name, run)}
            onClose={() => setPanel("record")}
          />
        )}
      </div>
    </>
  );
}
