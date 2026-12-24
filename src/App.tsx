import { useEffect, useRef, useState } from "react";
import { About } from "./About";
import { call, type FileEntry, type Folder, type Opened, type QueryEntry } from "./api";
import { BackupsDialog } from "./Backups";
import type { Layout } from "./DataView";
import { toRequest } from "./edits";
import { DEFAULTS, type ExportChoices, ExportDialog, type ExportSource } from "./ExportDialog";
import { Flag } from "./Flag";
import { displayName } from "./format";
import { CODES, isLanguage, LANGUAGES, type Language, LanguageContext, setLanguage, t } from "./i18n";
import { translateError } from "./i18n/errors";
import { LibraryDialog } from "./Library";
import { useUpdates } from "./NewVersion";
import { Palette, type Target } from "./Palette";
import {
  chooseFile,
  chooseFolder,
  isMac,
  launchFile,
  onFileDrop,
  onMenu,
  openRepository,
  onQuit,
  quit,
  setTitle,
  systemLanguage,
  updateMenu,
} from "./platform";
import { Settings, settingsPlace } from "./Settings";
import { type Scan, scanFolder, Start } from "./Start";
import { isTheme, setTheme, type Theme, THEMES } from "./theme";
import { Button, Confirm, report, toast, Toaster, useLatest } from "./ui";
import type { Updates } from "./updates";
import { Workspace, type WorkspaceActions } from "./Workspace";

const NAME = "ObjectBox Browser";
const SHORTCUTS: Record<string, string> = {
  k: "palette",
  // Ctrl+Y repeats an edit outside of macOS.
  [isMac ? "y" : "h"]: "history",
  e: "export",
  o: "open",
  r: "reload",
  t: "new_sql",
  w: "close",
  ",": "settings",
};

export function App() {
  const [version, setVersion] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [folders, setFolders] = useState<Folder[]>([]);
  const [startTab, setStartTab] = useState<"files" | "folders">("files");
  const [scan, setScan] = useState<Scan | null>(null);
  const [file, setFile] = useState<Opened | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const [dropping, setDropping] = useState(false);
  const [layouts, setLayouts] = useState<Record<string, Layout>>({});
  const [choices, setChoices] = useState<ExportChoices>(DEFAULTS);
  const [utc, setUtc] = useState(false);
  /** Drawing again shows the texts of the new language. */
  const [language, setShownLanguage] = useState<Language>("en");
  const [theme, setShownTheme] = useState<Theme>("system");
  const [settingsAt, setSettingsAt] = useState<HTMLElement | null>(null);
  const [dialog, setDialog] = useState<
    "about" | "library" | "backups" | { targets: Target[] } | { source: ExportSource } | { discard: () => void } | null
  >(null);
  const [ready, setReady] = useState(false);
  const updates = useUpdates(version);
  const exportSource = useRef<(() => ExportSource | null) | null>(null);
  const workspace = useRef<WorkspaceActions | null>(null);

  const reload = () => {
    call<FileEntry[]>({ cmd: "files" }).then(setFiles, report);
    call<Folder[]>({ cmd: "folders" }).then(setFolders, report);
  };

  /** Runs something that closes the file, after asking if changes would be lost. */
  const guarded = (run: () => void) => {
    if (workspace.current?.pending().length) setDialog({ discard: run });
    else run();
  };
  const open = useLatest((path: string) => guarded(() => void openNow.current(path)));
  const openNow = useLatest(async (path: string) => {
    if (opening) return;
    setOpening(path);
    try {
      const next = await call<Opened>({ cmd: "open", path });
      if (file) void call({ cmd: "close", session: file.session }).catch(() => {});
      setFile(next);
      setDialog(null);
    } catch (error) {
      report(error);
    } finally {
      setOpening(null);
      reload();
    }
  });
  const leave = async () => {
    if (!file) return;
    setFile(null);
    // The state of the file is saved while the view closes.
    setTimeout(() => {
      call({ cmd: "close", session: file.session }).catch(() => {});
      reload();
    });
  };
  const shown = useLatest(file);
  const refresh = async () => {
    if (!file || opening) return;
    setOpening(file.path);
    try {
      const sent = workspace.current?.pending() ?? [];
      const changes = toRequest(sent, file);
      const next = await call<Opened & { outdated: string[] }>({ cmd: "refresh", session: file.session, changes });
      if (shown.current?.session !== file.session) {
        // The user left the file in the meantime.
        return void call({ cmd: "close", session: next.session }).catch(() => {});
      }
      setFile(next);
      workspace.current?.compared(sent, next.outdated);
      if (next.outdated.length) report({ message: t.outdatedChanges(next.outdated.length) });
      else toast(next.version === file.version ? t.nothingChanged : t.reloaded);
    } catch (error) {
      report(error);
    } finally {
      setOpening(null);
    }
  };
  const startScan = (path: string) => {
    if (scan) return toast(t.otherScan);
    guarded(async () => {
      setStartTab("folders");
      if (file) await leave();
      await scanFolder(path, setScan);
      reload();
    });
  };
  const openAny = useLatest(async (path: string) => {
    try {
      const found = await call<{ file?: string; folder?: string }>({ cmd: "resolve", path });
      if (found.file) open.current(found.file);
      else if (found.folder) startScan(found.folder);
    } catch (error) {
      report(error);
    }
  });
  const startExport = (format?: "csv" | "json") => {
    const source = exportSource.current?.();
    if (source?.running) return toast(t.stillLoading);
    if (!source?.rows) return toast(t.noRowsToExport);
    if (format) changeChoices({ ...choices, format });
    setDialog({ source });
  };
  const changeChoices = (next: ExportChoices) => {
    setChoices(next);
    call({ cmd: "set", key: "export", value: next }).catch(() => {});
  };

  const layoutTimer = useRef(0);
  const changeLayout = (entity: string, layout: Layout) => {
    const next = { ...layouts, [entity]: layout };
    setLayouts(next);
    clearTimeout(layoutTimer.current);
    layoutTimer.current = window.setTimeout(() => {
      call({ cmd: "set", key: "layouts", value: next }).catch(() => {});
    }, 400);
  };
  const changeUtc = () => {
    setUtc(!utc);
    call({ cmd: "set", key: "utc", value: !utc }).catch(() => {});
  };

  const showLanguage = (next: Language) => {
    setLanguage(next);
    setShownLanguage(next);
  };
  const changeLanguage = (next: Language) => {
    showLanguage(next);
    call({ cmd: "set", key: "language", value: next }).catch(report);
  };

  const showTheme = (next: Theme) => {
    setShownTheme(next);
    setTheme(next).catch(report);
  };
  const changeTheme = (next: Theme) => {
    showTheme(next);
    call({ cmd: "set", key: "theme", value: next }).catch(report);
  };
  useEffect(() => {
    if (ready) updateMenu(theme).catch(report);
  }, [ready, language, theme]);

  const openPalette = async () => {
    const targets = workspace.current?.targets() ?? [];
    const queries = file
      ? await call<QueryEntry[]>({ cmd: "queries", path: null, text: "" }).catch((): QueryEntry[] => [])
      : [];
    const action = (icon: Target["icon"], text: string, id: string): Target => ({
      icon,
      text,
      hint: t.action,
      run: () => perform.current(id),
    });
    setDialog({
      targets: [
        ...targets,
        ...queries
          .filter((q) => q.name)
          .map((q): Target => ({
            icon: "sql",
            text: q.name,
            hint: t.savedQuery,
            more: q.sql,
            run: () => workspace.current?.openQuery(q),
          })),
        ...files
          .filter((f) => !f.missing && f.path !== file?.path)
          .map((f): Target => ({
            icon: "box",
            text: displayName(f),
            hint: t.file,
            more: f.path,
            run: () => open.current(f.path),
          })),
        ...(file
          ? [
              { ...action("out", t.exportAs("CSV"), ""), run: () => startExport("csv") },
              { ...action("out", t.exportAs("JSON"), ""), run: () => startExport("json") },
              action("plus", t.newSqlTab, "new_sql"),
              action("clock", t.queryHistory, "history"),
              action("refresh", t.reloadFile, "reload"),
              action("pencil", t.editHint, "edit_records"),
            ]
          : []),
        action("box", t.openFile, "open"),
        action("folder", t.scanFolder, "scan"),
        action("gear", t.settings, "settings"),
        action("clock", t.backups, "backups"),
        action("gear", t.library, "library"),
        action("refresh", t.checkUpdates, "updates"),
        action("info", t.about, "about"),
        ...THEMES.filter((id) => id !== theme).map((id): Target => ({
          icon: "gear",
          text: t.themes[id],
          hint: t.appearance,
          more: t.appearance,
          run: () => changeTheme(id),
        })),
        ...CODES.filter((code) => code !== language).map((code): Target => ({
          icon: <Flag language={code} />,
          text: LANGUAGES[code].name,
          hint: t.language,
          // So that the word for language finds them, in any language.
          more: CODES.map((c) => LANGUAGES[c].texts.language).join(" "),
          run: () => changeLanguage(code),
        })),
      ],
    });
  };

  const last = useRef({ id: "", at: 0 });
  const askToQuit = useLatest(() => {
    const leave = !workspace.current?.pending().length;
    void quit(leave).catch(report);
    if (!leave) setDialog({ discard: () => void quit(true).catch(report) });
  });
  const act = useLatest((id: string) => {
    // A shortcut can arrive twice, from the menu and from the page.
    const now = performance.now();
    if (last.current.id === id && now - last.current.at < 200) return;
    last.current = { id, at: now };
    // An open dialog blocks everything that needs the window behind it.
    if (dialog && id !== "about" && id !== "repository") return;
    perform.current(id);
  });
  const perform = useLatest((id: string) => {
    const [kind, code] = id.split(":");
    if (kind === "language" && isLanguage(code)) return changeLanguage(code);
    if (kind === "theme" && isTheme(code)) return changeTheme(code);
    switch (id) {
      case "about":
        return setDialog("about");
      case "settings":
        return setSettingsAt(settingsAt ? null : settingsPlace());
      case "repository":
        return void openRepository().catch(report);
      case "updates":
        return void updates.check();
      case "palette":
        return void openPalette();
      case "history":
        return workspace.current?.toggleHistory();
      case "export":
        return file ? startExport() : undefined;
      case "reload":
        return void refresh();
      case "new_sql":
        return workspace.current?.newTab();
      case "edit_records":
        return workspace.current?.toggleEditing();
      case "library":
      case "backups":
        return setDialog(id);
      case "close":
        return workspace.current?.closeTab() ? undefined : guarded(() => void leave());
      case "open":
        return void chooseFile().then((path) => void (path && open.current(path)), report);
      case "scan":
        return void chooseFolder().then((path) => void (path && startScan(path)), report);
    }
  });

  useEffect(() => {
    const setting = <T,>(key: string, use: (value: T) => void) =>
      call<T | null>({ cmd: "setting", key }).then((value) => value !== null && use(value));
    const settings = [
      call<{ notice: string | null; version: string }>({ cmd: "start" }).then((info) => {
        setVersion(info.version);
        setNotice(info.notice);
      }),
      setting<Record<string, Layout>>("layouts", setLayouts),
      setting<Partial<ExportChoices>>("export", (value) => setChoices({ ...DEFAULTS, ...value })),
      setting<boolean>("utc", setUtc),
      call<Partial<Updates> | null>({ cmd: "setting", key: "updates" }).then(updates.load),
      setting<unknown>("theme", (value) => isTheme(value) && showTheme(value)),
      Promise.all([call<unknown>({ cmd: "setting", key: "language" }), systemLanguage()]).then(([chosen, system]) =>
        showLanguage(isLanguage(chosen) ? chosen : system),
      ),
    ];
    void Promise.all(settings)
      .catch(report)
      .then(() => {
        setReady(true);
        reload();
        return launchFile();
      })
      .then((path) => void (path && openAny.current(path)), report);
    const stops = [
      onMenu((id) => act.current(id)),
      onQuit(() => askToQuit.current()),
      onFileDrop(setDropping, (path) => {
        setDropping(false);
        void openAny.current(path);
      }),
    ];
    const key = (e: KeyboardEvent) => {
      // On keyboards with other letters, such as Russian ones, the place of the key counts.
      const letter = /^[a-z,]$/i.test(e.key) ? e.key : e.code.replace("Key", "").replace("Comma", ",");
      const id = SHORTCUTS[letter.toLowerCase()];
      if (!id || !(isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey) || e.altKey || e.shiftKey) return;
      e.preventDefault();
      act.current(id);
    };
    addEventListener("keydown", key);
    return () => {
      removeEventListener("keydown", key);
      for (const stop of stops) stop();
    };
  }, []);

  useEffect(() => {
    setTitle(file ? `${displayName(file)} – ${NAME}` : NAME);
  }, [file]);

  if (!ready) return <Toaster />;
  return (
    <LanguageContext value={language}>
      {notice && (
        <div className="notice" role="alert">
          <span className="grow">{translateError(notice)}</span>
          <Button onClick={() => setNotice(null)}>{t.close}</Button>
        </div>
      )}
      {file ? (
        <Workspace
          key={file.path}
          file={file}
          reloading={!!opening}
          onReload={() => void refresh()}
          onLeave={() => guarded(() => void leave())}
          onPalette={() => void openPalette()}
          onExport={startExport}
          exportSource={exportSource}
          actions={workspace}
          layouts={layouts}
          onLayout={changeLayout}
          utc={utc}
          onUtc={changeUtc}
          newVersion={updates.chip}
          onSettings={setSettingsAt}
          onOpen={(path) => open.current(path)}
          onApplied={setFile}
        />
      ) : (
        <Start
          files={files}
          folders={folders}
          scan={scan}
          tab={startTab}
          onTab={setStartTab}
          opening={opening}
          dropping={dropping}
          onOpen={(path) => open.current(path)}
          onScan={startScan}
          onChanged={reload}
          newVersion={updates.chip}
          onSettings={setSettingsAt}
        />
      )}
      {file && dropping && <div className="drop-cover">{t.dropToOpen}</div>}
      {settingsAt && (
        <Settings
          at={settingsAt}
          theme={theme}
          onTheme={changeTheme}
          onLanguage={changeLanguage}
          updates={updates.on}
          onUpdates={updates.setOn}
          onShow={(what) => {
            setSettingsAt(null);
            setDialog(what);
          }}
          onClose={() => setSettingsAt(null)}
        />
      )}
      {dialog === "library" && <LibraryDialog onClose={() => setDialog(null)} />}
      {dialog === "backups" && (
        <BackupsDialog
          onOpen={(path) => {
            setDialog(null);
            open.current(path);
          }}
          onRestored={(path) => {
            reload();
            if (path === file?.path) void refresh();
          }}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog && typeof dialog === "object" && "discard" in dialog && (
        <Confirm
          title={t.discardQuestion(workspace.current?.pending().length ?? 0)}
          text={t.discardHint}
          action={t.discard}
          back={t.keepEditing}
          onClose={() => setDialog(null)}
          onConfirm={() => {
            setDialog(null);
            // Opening the same file again would keep them.
            workspace.current?.discard();
            dialog.discard();
          }}
        />
      )}
      {dialog === "about" && <About version={version} onClose={() => setDialog(null)} />}
      {dialog && typeof dialog === "object" && "targets" in dialog && (
        <Palette targets={dialog.targets} onClose={() => setDialog(null)} />
      )}
      {dialog && typeof dialog === "object" && "source" in dialog && (
        <ExportDialog
          source={dialog.source}
          choices={choices}
          onChoices={changeChoices}
          onClose={() => setDialog(null)}
        />
      )}
      <Toaster />
    </LanguageContext>
  );
}
