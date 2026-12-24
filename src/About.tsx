import logo from "../assets/logo/app-icon.svg";
import { t } from "./i18n";
import { openLicenses, openRepository } from "./platform";
import { Dialog, IconButton, report } from "./ui";

export function About(props: { version: string; onClose: () => void }) {
  return (
    <Dialog label={t.about} className="about" onClose={props.onClose}>
      <div className="shut">
        <IconButton icon="x" title={t.close} onClick={props.onClose} />
      </div>
      <img src={logo} alt="" width={96} height={96} />
      <h2>ObjectBox Browser</h2>
      <p className="dim">{t.version(props.version)}</p>
      <dl>
        <dt>{t.author}</dt>
        <dd>Chung Tran</dd>
        <dt>GitHub</dt>
        <dd>
          <button type="button" className="link" onClick={() => openRepository().catch(report)}>
            chungtran4078/ObjectBoxBrowser
          </button>
        </dd>
        <dt>{t.license}</dt>
        <dd>MIT</dd>
        <dt>{t.libraries}</dt>
        <dd>
          <button type="button" className="link" onClick={() => openLicenses().catch(report)}>
            {t.showLicenses}
          </button>
        </dd>
      </dl>
    </Dialog>
  );
}
