import { useEffect, useRef, useState } from "react";
import { About } from "./About";
import { call, type FileEntry, type Folder, type Opened, type QueryEntry } from "./api";
import type { Layout } from "./DataView";
import { DEFAULTS, type ExportChoices, ExportDialog, type ExportSource } from "./ExportDialog";
import { displayName } from "./format";
import { Palette, type Target } from "./Palette";
import {
  chooseFile,
  chooseFolder,
  isMac,
  launchFile,
  onFileDrop,
  onMenu,
  openRepository,
  setTitle,
} from "./platform";
import { type Scan, scanFolder, Start } from "./Start";
import { Button, report, toast, Toaster, useLatest } from "./ui";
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
  const [dialog, setDialog] = useState<"about" | { targets: Target[] } | { source: ExportSource } | null>(null);
  const [ready, setReady] = useState(false);
  const exportSource = useRef<(() => ExportSource | null) | null>(null);
  const workspace = useRef<WorkspaceActions | null>(null);

  const reload = () => {
    call<FileEntry[]>({ cmd: "files" }).then(setFiles, report);
    call<Folder[]>({ cmd: "folders" }).then(setFolders, report);
  };

  const open = useLatest(async (path: string) => {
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
      const next = await call<Opened>({ cmd: "refresh", session: file.session });
      if (shown.current?.session !== file.session) {
        // The user left the file in the meantime.
        return void call({ cmd: "close", session: next.session }).catch(() => {});
      }
      setFile(next);
      toast(next.version === file.version ? "Nothing changed since the last load." : "Reloaded");
    } catch (error) {
      report(error);
    } finally {
      setOpening(null);
    }
  };
  const startScan = async (path: string) => {
    if (scan) return toast("Another scan is still running.");
    setStartTab("folders");
    if (file) await leave();
    await scanFolder(path, setScan);
    reload();
  };
  const openAny = useLatest(async (path: string) => {
    try {
      const found = await call<{ file?: string; folder?: string }>({ cmd: "resolve", path });
      if (found.file) await open.current(found.file);
      else if (found.folder) await startScan(found.folder);
    } catch (error) {
      report(error);
    }
  });
  const startExport = (format?: "csv" | "json") => {
    const source = exportSource.current?.();
    if (source?.running) return toast("The rows are still loading. Try again when they are complete.");
    if (!source?.rows) return toast("There are no rows to export here.");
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

  const openPalette = async () => {
    const targets = workspace.current?.targets() ?? [];
    const queries = file
      ? await call<QueryEntry[]>({ cmd: "queries", path: null, text: "" }).catch((): QueryEntry[] => [])
      : [];
    const action = (icon: Target["icon"], text: string, id: string): Target => ({
      icon,
      text,
      hint: "Action",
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
            hint: "Saved query",
            more: q.sql,
            run: () => workspace.current?.openQuery(q),
          })),
        ...files
          .filter((f) => !f.missing && f.path !== file?.path)
          .map((f): Target => ({
            icon: "box",
            text: displayName(f),
            hint: "File",
            more: f.path,
            run: () => void open.current(f.path),
          })),
        ...(file
          ? [
              { ...action("out", "Export as CSV", ""), run: () => startExport("csv") },
              { ...action("out", "Export as JSON", ""), run: () => startExport("json") },
              action("plus", "New SQL tab", "new_sql"),
              action("clock", "Query history", "history"),
              action("refresh", "Reload file", "reload"),
            ]
          : []),
        action("box", "Open file", "open"),
        action("folder", "Scan folder", "scan"),
        action("info", `About ${NAME}`, "about"),
      ],
    });
  };

  const last = useRef({ id: "", at: 0 });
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
    switch (id) {
      case "about":
        return setDialog("about");
      case "repository":
        return void openRepository().catch(report);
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
      case "close":
        return workspace.current?.closeTab() ? undefined : void leave();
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
      onFileDrop(setDropping, (path) => {
        setDropping(false);
        void openAny.current(path);
      }),
    ];
    const key = (e: KeyboardEvent) => {
      const id = SHORTCUTS[e.key.toLowerCase()];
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
    <>
      {notice && (
        <div className="notice" role="alert">
          <span className="grow">{notice}</span>
          <Button onClick={() => setNotice(null)}>Close</Button>
        </div>
      )}
      {file ? (
        <Workspace
          key={file.path}
          file={file}
          reloading={!!opening}
          onReload={() => void refresh()}
          onLeave={() => void leave()}
          onPalette={() => void openPalette()}
          onExport={startExport}
          exportSource={exportSource}
          actions={workspace}
          layouts={layouts}
          onLayout={changeLayout}
          utc={utc}
          onUtc={changeUtc}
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
          onOpen={(path) => void open.current(path)}
          onScan={(path) => void startScan(path)}
          onChanged={reload}
        />
      )}
      {file && dropping && <div className="drop-cover">Drop to open</div>}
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
    </>
  );
}
