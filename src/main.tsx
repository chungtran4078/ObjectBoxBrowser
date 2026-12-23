import { Component, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import "./style.css";

/** Shows a way out instead of an empty window. */
class Guard extends Component<{ children: ReactNode }, { error?: Error }> {
  state: { error?: Error } = {};
  static getDerivedStateFromError = (error: Error) => ({ error });
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="empty">
        <p>Something went wrong in this view: {this.state.error.message}</p>
        <button type="button" className="btn go" onClick={() => location.reload()}>
          Restart view
        </button>
      </div>
    );
  }
}

const dark = matchMedia("(prefers-color-scheme: dark)");
const theme = () => {
  document.documentElement.dataset.theme = dark.matches ? "dark" : "light";
};
theme();
dark.addEventListener("change", theme);

createRoot(document.getElementById("root") as HTMLElement).render(
  <Guard>
    <App />
  </Guard>,
);
