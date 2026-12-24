import { useState } from "react";
import { call } from "./api";
import { bytes, shortPath, when } from "./format";
import { t } from "./i18n";
import { reveal } from "./platform";
import { Button, Dialog, IconButton, report, toast, useLoaded } from "./ui";

interface Backup {
  id: string;
  /** The copy. */
  path: string;
  size: number;
  /** The file that was copied. */
  source: string;
  madeAt: number;
  changes: number | null;
}

/** Copies from before the app changed files. */
export function BackupsDialog(props: {
  onOpen: (path: string) => void;
  onRestored: (path: string) => void;
  onClose: () => void;
}) {
  const [version, setVersion] = useState(0);
  /** The button that was clicked once and needs a second click. */
  const [asked, setAsked] = useState<string | null>(null);
  const { value, error } = useLoaded(() => call<Backup[]>({ cmd: "backups", path: null }), [version]);
  const reload = () => {
    setAsked(null);
    setVersion((n) => n + 1);
  };
  const restore = async (backup: Backup) => {
    if (asked !== backup.id) return setAsked(backup.id);
    try {
      const answer = await call<{ path?: string; inUse?: { name: string | null } }>({ cmd: "restore_backup", id: backup.id });
      if (answer.inUse) return report({ message: `${t.inUse(answer.inUse.name ?? t.anotherProgram)} ${t.closeItFirst}` });
      toast(t.restored);
      props.onRestored(backup.source);
    } catch (e) {
      report(e);
    } finally {
      reload();
    }
  };
  const total = value?.reduce((sum, backup) => sum + backup.size, 0) ?? 0;

  return (
    <Dialog label={t.backups} onClose={props.onClose}>
      <header>
        <h2 className="grow cut">{t.backups}</h2>
        <IconButton icon="x" title={t.close} onClick={props.onClose} />
      </header>
      <div className="backups">
        {error && <p className="err">{error}</p>}
        {value?.length === 0 && <p className="empty">{t.noBackups}</p>}
        {value?.map((backup) => (
          <div className="line-item" key={backup.id}>
            <button type="button" className="open" title={backup.source} onClick={() => props.onOpen(backup.path)}>
              <b className="cut">{shortPath(backup.source)}</b>
              <span className="dim">
                {when(backup.madeAt)}, {bytes(backup.size)},{" "}
                {backup.changes === null ? t.beforeRestore : t.beforeChanges(backup.changes)}
              </span>
            </button>
            <Button danger={asked === backup.id} onClick={() => void restore(backup)}>
              {asked === backup.id ? t.restoreAgain : t.restore}
            </Button>
            <IconButton icon="folder" title={t.showInFolder} onClick={() => void reveal(backup.path).catch(report)} />
            <IconButton
              icon="trash"
              title={t.deleteBackup}
              onClick={() => call({ cmd: "delete_backup", id: backup.id }).then(reload, report)}
            />
          </div>
        ))}
      </div>
      {!!value?.length && (
        <footer>
          <span className="grow dim">
            {t.keptBackups} {bytes(total)}
          </span>
          <Button
            danger={asked === "all"}
            onClick={() => {
              if (asked === "all") call({ cmd: "delete_backups" }).then(reload, report);
              else setAsked("all");
            }}
          >
            {asked === "all" ? t.deleteAllAgain : t.deleteAll}
          </Button>
        </footer>
      )}
    </Dialog>
  );
}
