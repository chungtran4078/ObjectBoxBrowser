import { useState } from "react";
import { call, failure } from "./api";
import { t } from "./i18n";
import { translateError } from "./i18n/errors";
import { chooseLibrary, openLibraryPage } from "./platform";
import { Button, Dialog, IconButton, report, useLoaded } from "./ui";

export interface LibraryState {
  /** The library that the user chose. */
  path: string | null;
  version?: string;
  found?: string | null;
  error?: string;
}

export const loadLibrary = () => call<LibraryState>({ cmd: "library" });

/** Lets the user choose the ObjectBox library, which writes the changes. */
export function LibraryDialog(props: { onReady?: () => void; onClose: () => void }) {
  const [chosen, setChosen] = useState<LibraryState | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const { value } = useLoaded(loadLibrary, []);
  const state = chosen ?? value;

  const use = async (path: string | null) => {
    if (!path) return;
    setBusy(true);
    setError("");
    try {
      setChosen(await call<LibraryState>({ cmd: "set_library", path }));
      props.onReady?.();
    } catch (e) {
      setError(failure(e).message);
    } finally {
      setBusy(false);
    }
  };
  const problem = error || (state?.error && translateError(state.error));

  return (
    <Dialog label={t.library} className="small" onClose={props.onClose}>
      <header>
        <h2 className="grow cut">{t.library}</h2>
        <IconButton icon="x" title={t.close} onClick={props.onClose} />
      </header>
      <div className="note">
        <p>{t.libraryHint}</p>
        {state?.path && (
          <p>
            {state.version && <b>{t.version(state.version)}</b>} <code>{state.path}</code>
          </p>
        )}
        {!state?.path && state?.found && (
          <p>
            {t.libraryFound} <code>{state.found}</code>
          </p>
        )}
        <p className="dim">{t.libraryTrust}</p>
        {problem && (
          <p className="err" role="alert">
            {problem}
          </p>
        )}
      </div>
      <footer>
        <Button onClick={() => void openLibraryPage().catch(report)}>{t.downloadPage}</Button>
        <span className="grow" />
        <Button disabled={busy} onClick={() => void chooseLibrary().then(use, report)}>
          {t.chooseFile}
        </Button>
        {state?.found && !state.version && (
          <Button primary disabled={busy} onClick={() => void use(state.found ?? null)}>
            {t.useFound}
          </Button>
        )}
        {state?.version && (
          <Button primary onClick={props.onClose}>
            {t.done}
          </Button>
        )}
      </footer>
    </Dialog>
  );
}
