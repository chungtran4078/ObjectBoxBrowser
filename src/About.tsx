import logo from "../assets/logo/app-icon.svg";
import { openRepository } from "./platform";
import { Dialog, IconButton, report } from "./ui";

export function About(props: { version: string; onClose: () => void }) {
  return (
    <Dialog label="About ObjectBox Browser" className="about" onClose={props.onClose}>
      <div className="shut">
        <IconButton icon="x" title="Close" onClick={props.onClose} />
      </div>
      <img src={logo} alt="" width={96} height={96} />
      <h2>ObjectBox Browser</h2>
      <p className="dim">Version {props.version}</p>
      <p>View and query ObjectBox database files. Files are never changed.</p>
      <dl>
        <dt>Author</dt>
        <dd>Chung Tran</dd>
        <dt>GitHub</dt>
        <dd>
          <button type="button" className="link" onClick={() => openRepository().catch(report)}>
            chungtran4078/ObjectBoxBrowser
          </button>
        </dd>
        <dt>License</dt>
        <dd>MIT</dd>
      </dl>
      <p className="dim small">Not affiliated with ObjectBox Ltd.</p>
    </Dialog>
  );
}
