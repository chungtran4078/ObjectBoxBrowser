import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { t } from "./i18n";
import { Icon } from "./icons";
import { openReleases } from "./platform";
import { report, toast } from "./ui";
import { due, isNewer, latestVersion, NEVER, offered, type Updates } from "./updates";

const download = () => void openReleases().catch(report);

/** Looks for a newer version once a day, after `load` has got what was saved. */
export function useUpdates(version: string) {
  const [updates, setUpdates] = useState(NEVER);
  // An answer can arrive after another change, so changes start from here and not from a drawing.
  const latest = useRef(NEVER);
  const asking = useRef(false);
  // Without the saved state, the app would ask although the user has switched that off.
  const [loaded, setLoaded] = useState(false);
  const show = (next: Updates) => {
    latest.current = next;
    setUpdates(next);
  };
  /** Null if nothing was saved yet. */
  const load = (saved: Partial<Updates> | null) => {
    show({ ...NEVER, ...saved });
    setLoaded(true);
  };
  const change = (part: Partial<Updates>) => {
    show({ ...latest.current, ...part });
    call({ cmd: "set", key: "updates", value: latest.current }).catch(() => {});
  };

  useEffect(() => {
    if (!loaded || !due(latest.current, Date.now())) return;
    // Without a connection, the next start tries again. Nobody asked, so nobody is told.
    latestVersion().then((found) => change({ at: Date.now(), latest: found }), () => {});
  }, [loaded, updates.on]);

  /** For the user, who wants an answer in any case. */
  const check = async () => {
    if (asking.current) return;
    asking.current = true;
    toast(t.checkingUpdates);
    try {
      const found = await latestVersion();
      change({ at: Date.now(), latest: found, closed: "" });
      if (isNewer(found, version)) toast(t.newVersion(found), { label: t.downloadPage, run: download });
      else toast(t.upToDate(version));
    } catch {
      report({ message: t.updatesFailed });
    } finally {
      asking.current = false;
    }
  };

  const shown = offered(updates, version);
  return {
    load,
    check,
    on: updates.on,
    setOn: (on: boolean) => change({ on }),
    chip: shown && <NewVersion version={shown} onClose={() => change({ closed: shown })} />,
  };
}

/** Sits next to the settings. */
const NewVersion = (props: { version: string; onClose: () => void }) => (
  <span className="chip version">
    <button type="button" title={t.downloadPage} onClick={download}>
      {t.newVersion(props.version)}
    </button>
    <button type="button" title={t.skipVersion} aria-label={t.skipVersion} onClick={props.onClose}>
      <Icon name="x" />
    </button>
  </span>
);
