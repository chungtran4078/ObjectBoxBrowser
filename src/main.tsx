import { Component, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { t } from "./i18n";
import "./style.css";

/** Shows a way out instead of an empty window. */
class Guard extends Component<{ children: ReactNode }, { error?: Error }> {
  state: { error?: Error } = {};
  static getDerivedStateFromError = (error: Error) => ({ error });
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="empty">
        <p>{t.wentWrong(this.state.error.message)}</p>
        <button type="button" className="btn go" onClick={() => location.reload()}>
          {t.restartView}
        </button>
      </div>
    );
  }
}

createRoot(document.getElementById("root") as HTMLElement).render(
  <Guard>
    <App />
  </Guard>,
);
