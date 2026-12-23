import { useEffect, useState } from "react";
import { call, type QueryEntry } from "./api";
import { duration, shortPath, when } from "./format";
import { t } from "./i18n";
import { translateError } from "./i18n/errors";
import { Icon } from "./icons";
import { copyText } from "./platform";
import { type Anchor, Choice, composing, IconButton, Popover, report, Search, toast, useLoaded } from "./ui";

export function HistoryPanel(props: {
  path: string;
  /** Changes after every run. */
  version: number;
  /** A query that was just saved and has no name yet. */
  unnamed: number | null;
  onChanged: () => void;
  onOpen: (query: QueryEntry, run: boolean) => void;
  onClose: () => void;
}) {
  const [text, setText] = useState("");
  const [all, setAll] = useState(false);
  const [menu, setMenu] = useState<Anchor<"menu"> | null>(null);
  const [naming, setNaming] = useState<number | null>(null);
  useEffect(() => setNaming(props.unnamed), [props.unnamed]);
  const { value: entries, error } = useLoaded(
    () => call<QueryEntry[]>({ cmd: "queries", path: all ? null : props.path, text: text.trim() }),
    [all, text, props.path, props.version],
  );
  const change = (request: Parameters<typeof call>[0]) => call(request).then(props.onChanged, report);
  const update = (id: number, changes: object) => change({ cmd: "update_query", id, change: changes });

  return (
    <aside className="card right" aria-label={t.queryHistory}>
      <header>
        <h2 className="grow">{t.queryHistory}</h2>
        <IconButton icon="more" title={t.more} onClick={(at) => setMenu({ at, show: "menu" })} />
        <IconButton icon="x" title={t.close} onClick={props.onClose} />
      </header>
      <div className="tool">
        <Search label={t.searchQueries} value={text} onChange={setText} />
        <div>
          <Choice
            label={t.show}
            value={all}
            options={[
              [false, t.thisFile],
              [true, t.allFiles],
            ]}
            onChange={setAll}
          />
        </div>
      </div>
      <div className="scroll">
        {error && <p className="empty err">{error}</p>}
        {entries?.map((entry) => (
          <div className="hist" key={entry.id}>
            <button
              type="button"
              className="star"
              aria-pressed={entry.starred}
              title={entry.starred ? t.removeFromSaved : t.saveQuery}
              aria-label={entry.starred ? t.removeFromSaved : t.saveQuery}
              onClick={() => {
                void update(entry.id, entry.starred ? { starred: false, name: "" } : { starred: true });
                setNaming(entry.starred ? null : entry.id);
              }}
            >
              <Icon name="star" />
            </button>
            <div className="grow">
              {naming === entry.id ? (
                <NameField
                  label={t.queryName}
                  value={entry.name}
                  onDone={(name) => {
                    setNaming(null);
                    if (name !== null && name !== entry.name) void update(entry.id, { name });
                  }}
                />
              ) : (
                entry.name && (
                  <button type="button" className="name" title={t.rename} onClick={() => setNaming(entry.id)}>
                    {entry.name}
                  </button>
                )
              )}
              <pre>{entry.sql}</pre>
              <div className="meta">
                {when(entry.ranAt)}
                {" · "}
                {entry.runs === 0 ? (
                  t.notRunYet
                ) : entry.error ? (
                  <span className="err" title={translateError(entry.error)}>
                    {entry.error === "Cancelled" ? t.cancelled : t.failed}
                  </span>
                ) : (
                  `${t.rows(entry.rows ?? 0)} · ${duration(entry.ms ?? 0)}`
                )}
                {entry.runs > 1 && ` · ${t.runs(entry.runs)}`}
                {all && entry.path !== props.path && ` · ${shortPath(entry.path)}`}
              </div>
              <div className="acts">
                <button type="button" onClick={() => props.onOpen(entry, false)}>
                  {t.open}
                </button>
                <button type="button" onClick={() => props.onOpen(entry, true)}>
                  {t.run}
                </button>
                <button type="button" onClick={() => copyText(entry.sql).then(() => toast(t.copiedSql), report)}>
                  {t.copy}
                </button>
                <button type="button" onClick={() => change({ cmd: "forget_query", id: entry.id })}>
                  {t.remove}
                </button>
              </div>
            </div>
          </div>
        ))}
        {entries?.length === 0 && (
          <p className="empty">{text ? t.noQueryMatches : t.queriesAppearHere}</p>
        )}
      </div>
      {menu && <HistoryMenu at={menu.at} onClose={() => setMenu(null)} onChanged={props.onChanged} />}
    </aside>
  );
}

export function NameField(props: { label: string; value: string; onDone: (value: string | null) => void }) {
  const [value, setValue] = useState(props.value);
  return (
    <input
      className="field"
      autoFocus
      placeholder={props.label}
      aria-label={props.label}
      value={value}
      onChange={(e) => setValue(e.target.value)}
      onBlur={() => props.onDone(value.trim())}
      onKeyDown={(e) => {
        if (composing(e.nativeEvent)) return;
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") {
          e.stopPropagation();
          props.onDone(null);
        }
      }}
    />
  );
}

/** Privacy settings for both histories. */
export function HistoryMenu(props: { at: HTMLElement; onClose: () => void; onChanged: () => void }) {
  const [sure, setSure] = useState<"files" | "queries" | null>(null);
  const [version, setVersion] = useState(0);
  const { value } = useLoaded(() => call<boolean | null>({ cmd: "setting", key: "recording" }), [version]);
  const clear = (what: "files" | "queries") => {
    if (sure !== what) return setSure(what);
    props.onClose();
    call({ cmd: "clear", what }).then(() => {
      props.onChanged();
      toast(what === "files" ? t.clearedFiles : t.clearedQueries);
    }, report);
  };
  return (
    <Popover at={props.at} label={t.historySettings} onClose={props.onClose}>
      <label>
        <input
          type="checkbox"
          checked={value !== false}
          onChange={(e) =>
            call({ cmd: "set", key: "recording", value: e.target.checked }).then(() => setVersion((n) => n + 1), report)
          }
        />
        {t.remember}
      </label>
      <hr />
      {(["files", "queries"] as const).map((what) => (
        <button type="button" key={what} className={sure === what ? "err" : ""} onClick={() => clear(what)}>
          <Icon name="x" />
          {sure === what
            ? t.clearAgain
            : what === "files"
              ? t.clearFiles
              : t.clearQueries}
        </button>
      ))}
    </Popover>
  );
}

