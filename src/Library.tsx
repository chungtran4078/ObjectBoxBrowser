import { useState } from "react";
import { call, failure } from "./api";
import { t } from "./i18n";
import { translateError } from "./i18n/errors";
import { chooseLibrary, openLibraryPage } from "./platform";
import { Button, Dialog, IconButton, report, useLoaded } from "./ui";

export interface LibraryState {
  /** The library that the user chose instead of the included one. */
  path: string | null;
  /** Whether the app comes with a library. */
  included: boolean;
  version?: string;
  error?: string;
}

export const loadLibrary = () => call<LibraryState>({ cmd: "library" });

/** Shows the ObjectBox library, which writes the changes, and lets the user choose another one. */
export function LibraryDialog(props: { onReady?: () => void; onClose: () => void }) {
  const [chosen, setChosen] = useState<LibraryState | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const { value } = useLoaded(loadLibrary, []);
  const state = chosen ?? value;

  /** Without a path, the included library. */
  const use = async (path: string | null) => {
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
  const choose = async () => {
    const path = await chooseLibrary();
    if (path) await use(path);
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
        {state && (state.path || state.version) && (
          <p>
            {state.version && <b>{t.version(state.version)}</b>}{" "}
            {state.path ? <code>{state.path}</code> : t.libraryIncluded}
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
        <Button disabled={busy} onClick={() => void choose().catch(report)}>
          {t.chooseFile}
        </Button>
        {state?.path && state.included && (
          <Button primary={!state.version} disabled={busy} onClick={() => void use(null)}>
            {t.useIncluded}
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
