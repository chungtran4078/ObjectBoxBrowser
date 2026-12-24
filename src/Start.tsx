import { type ReactNode, useState } from "react";
import logo from "../assets/logo/app-icon.svg";
import { call, cancel, type FileEntry, type Folder, type FoundFile, newJob } from "./api";
import { bytes, displayName, when } from "./format";
import { HistoryMenu, NameField } from "./History";
import { t } from "./i18n";
import { Icon } from "./icons";
import { chooseFile, chooseFolder, reveal } from "./platform";
import { SettingsButton } from "./Settings";
import { type Anchor, Button, Choice, IconButton, Popover, report, Search, Spinner, toast } from "./ui";

export interface Scan {
  job: string;
  path: string;
  folders: number;
  found: FoundFile[];
}

/** Scans a folder and reports what it finds on the way. */
export async function scanFolder(path: string, update: (scan: Scan | null) => void) {
  let scan: Scan = { job: newJob(), path, folders: 0, found: [] };
  update(scan);
  try {
    const folder = await call<Folder>({ cmd: "scan", path, job: scan.job }, (event) => {
      scan = event.found ? { ...scan, found: [...scan.found, event.found] } : { ...scan, folders: event.folders };
      update(scan);
    });
    const total = folder.result.found.length;
    toast(folder.result.stopped ? t.scanStopped : t.foundDatabases(total));
  } catch (error) {
    report(error);
  } finally {
    update(null);
  }
}

export function Start(props: {
  files: FileEntry[];
  folders: Folder[];
  scan: Scan | null;
  tab: "files" | "folders";
  onTab: (tab: "files" | "folders") => void;
  opening: string | null;
  dropping: boolean;
  onOpen: (path: string) => void;
  onScan: (path: string) => void;
  onChanged: () => void;
  /** Tells about a new version, next to the settings. */
  newVersion: ReactNode;
  onSettings: (at: HTMLElement) => void;
}) {
  const [find, setFind] = useState("");
  const [menu, setMenu] = useState<Anchor<"history" | FileEntry> | null>(null);
  const [naming, setNaming] = useState<string | null>(null);
  const { scan } = props;
  const wanted = find.trim().toLowerCase();
  const matches = (...texts: string[]) => texts.some((text) => text.toLowerCase().includes(wanted));
  const change = (request: Parameters<typeof call>[0]) => call(request).then(props.onChanged, report);

  const pickFile = async () => {
    const path = await chooseFile().catch(report);
    if (path) props.onOpen(path);
  };
  const pickFolder = async () => {
    const path = await chooseFolder().catch(report);
    if (path) props.onScan(path);
  };
  const locate = async (file: FileEntry) => {
    const to = await chooseFile().catch(report);
    if (!to) return;
    try {
      await call({ cmd: "move_file", path: file.path, to });
      props.onOpen(to);
    } catch (error) {
      report(error);
    }
  };

  const files = props.files.filter((file) => matches(file.label, file.path));
  // A new folder is listed as soon as its scan starts.
  const folders: Folder[] =
    scan && !props.folders.some((f) => f.path === scan.path)
      ? [{ path: scan.path, scannedAt: 0, result: { found: [], denied: [], folders: 0, stopped: false } }, ...props.folders]
      : props.folders;
  const shown = menu?.show;

  return (
    <div className="start">
      <div className="corner">
        {props.newVersion}
        <SettingsButton onClick={props.onSettings} />
      </div>
      <div className="middle">
        <h1>
          <img src={logo} alt="" width={64} height={64} />
          <span>
            ObjectBox <span className="thin">Browser</span>
          </span>
        </h1>
        <div className={`drop${props.dropping ? " over" : ""}`}>
          <div className="grow">
            <b>{t.dropTitle}</b>
            <div className="dim">{t.dropHint}</div>
          </div>
          {props.opening && <Spinner />}
          <Button icon="folder" disabled={!!scan} onClick={pickFolder}>
            {t.scanFolder}
          </Button>
          <Button primary disabled={!!props.opening} onClick={pickFile}>
            {t.chooseFile}
          </Button>
        </div>

        <div className="lists">
          <Choice
            label={t.show}
            value={props.tab}
            options={[
              ["files", t.fileHistory],
              ["folders", t.folders],
            ]}
            onChange={props.onTab}
          />
          <span className="grow" />
          <Search label={t.searchFiles} value={find} onChange={setFind} />
          <IconButton icon="more" title={t.historySettings} onClick={(at) => setMenu({ at, show: "history" })} />
        </div>

        {props.tab === "files" ? (
          <div className="card files">
            {files.map((file) => (
              <div className="line-item" key={file.path}>
                <IconButton
                  icon="pin"
                  title={file.pinned ? t.unpin : t.pin}
                  on={file.pinned}
                  onClick={() => change({ cmd: "update_file", path: file.path, change: { pinned: !file.pinned } })}
                />
                {naming === file.path ? (
                  <div className="open">
                    <NameField
                      label={t.label}
                      value={file.label}
                      onDone={(label) => {
                        setNaming(null);
                        if (label !== null) void change({ cmd: "update_file", path: file.path, change: { label } });
                      }}
                    />
                  </div>
                ) : (
                  <button
                    type="button"
                    className="open"
                    onClick={() => (file.missing ? void locate(file) : props.onOpen(file.path))}
                  >
                    <div className="cut">
                      <b>{displayName(file)}</b>
                      {file.missing && <span className="tag">{t.missing}</span>}
                    </div>
                    <div className="dim cut" title={file.path}>
                      {file.path}
                    </div>
                  </button>
                )}
                {file.missing ? (
                  <Button onClick={() => void locate(file)}>{t.locate}</Button>
                ) : (
                  <>
                    <span className="dim size-col">{bytes(file.size)}</span>
                    <span className="dim when">{when(file.openedAt)}</span>
                  </>
                )}
                <IconButton icon="more" title={t.more} onClick={(at) => setMenu({ at, show: file })} />
              </div>
            ))}
            {!files.length && (
              <p className="empty">{wanted ? t.noFileMatches : t.filesAppearHere}</p>
            )}
          </div>
        ) : folders.length ? (
          folders.map((folder) => {
            const active = scan?.path === folder.path ? scan : null;
            const { denied, stopped } = folder.result;
            const found = active ? active.found : folder.result.found;
            const relative = (path: string) => path.slice(folder.path.length).replace(/^[/\\]/, "") || path;
            const listed = found.filter((file) => matches(folder.path, file.path));
            return (
              <section className="card files" key={folder.path} aria-label={folder.path}>
                <div className="line-item title">
                  <span className="mark">{active ? <Spinner /> : <Icon name="folder" />}</span>
                  <div className="grow">
                    <b className="cut" title={folder.path}>
                      {folder.path}
                    </b>
                    <div className="dim cut">
                      {active
                        ? t.scanning(active.folders, found.length)
                        : t.scanned(found.length, when(folder.scannedAt), stopped)}
                      {!active && denied.length > 0 && (
                        <span title={denied.join("\n")}>{t.noPermission(denied.length)}</span>
                      )}
                    </div>
                  </div>
                  {active ? (
                    <Button onClick={() => cancel(active.job)}>{t.stop}</Button>
                  ) : (
                    <>
                      <Button icon="refresh" disabled={!!scan} onClick={() => props.onScan(folder.path)}>
                        {t.scanAgain}
                      </Button>
                      <IconButton
                        icon="x"
                        title={t.removeFolder}
                        onClick={() => change({ cmd: "forget_folder", path: folder.path })}
                      />
                    </>
                  )}
                </div>
                {listed.map((file) => (
                  <div className="line-item" key={file.path}>
                    <span className="mark">
                      <Icon name="box" />
                    </span>
                    <button type="button" className="open" onClick={() => props.onOpen(file.path)}>
                      <b className="cut">{relative(file.path)}</b>
                      <div className="dim cut">{t.entities(file.entities)}</div>
                    </button>
                    <span className="dim size-col">{bytes(file.size)}</span>
                    <span className="dim when">{when(file.modified)}</span>
                  </div>
                ))}
                {!active && !listed.length && (
                  <p className="empty">{wanted ? t.noFileMatches : t.noDatabases}</p>
                )}
              </section>
            );
          })
        ) : (
          <div className="card empty">
            {t.scanHint}
            <br />
            <Button icon="folder" onClick={pickFolder}>
              {t.scanFolder}
            </Button>
          </div>
        )}
      </div>

      {menu && shown === "history" && (
        <HistoryMenu at={menu.at} onClose={() => setMenu(null)} onChanged={props.onChanged} />
      )}
      {menu && typeof shown === "object" && (
        <Popover at={menu.at} label={displayName(shown)} onClose={() => setMenu(null)}>
          <button
            type="button"
            onClick={() => {
              setMenu(null);
              setNaming(shown.path);
            }}
          >
            <Icon name="text" />
            {shown.label ? t.changeLabel : t.addLabel}
          </button>
          <button
            type="button"
            disabled={shown.missing}
            onClick={() => {
              setMenu(null);
              reveal(shown.path).catch(report);
            }}
          >
            <Icon name="folder" />
            {t.showInFolder}
          </button>
          <hr />
          <button
            type="button"
            onClick={() => {
              setMenu(null);
              void change({ cmd: "forget_file", path: shown.path });
            }}
          >
            <Icon name="x" />
            {t.removeFromHistory}
          </button>
        </Popover>
      )}
    </div>
  );
}
