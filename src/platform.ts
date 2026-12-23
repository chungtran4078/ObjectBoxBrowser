// What the window system offers. Falls back to browser features during development.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";

export const isMac = navigator.userAgent.includes("Mac");
export const modifier = isMac ? "⌘" : "Ctrl+";
const inApp = isTauri();

const ask = (text: string, initial?: string) => window.prompt(text, initial) || null;

export async function chooseFile(): Promise<string | null> {
  if (!inApp) return ask("Path of the file");
  return open({
    title: "Open ObjectBox database",
    filters: [
      { name: "ObjectBox database", extensions: ["mdb"] },
      { name: "All files", extensions: ["*"] },
    ],
  });
}

export async function chooseFolder(): Promise<string | null> {
  if (!inApp) return ask("Path of the folder");
  return open({ title: "Scan folder", directory: true });
}

export async function chooseTarget(name: string): Promise<string | null> {
  if (!inApp) return ask("Save as", name);
  const extension = name.split(".").pop() ?? "";
  return save({ defaultPath: name, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] });
}

export async function copyText(text: string) {
  if (inApp) await invoke("copy_text", { text });
  else await navigator.clipboard.writeText(text);
}

/** Shows a file in Finder or Explorer. */
export const reveal = async (path: string) => void (inApp && (await invoke("reveal", { path })));

/** Opens the project page in the browser. */
export async function openRepository() {
  if (inApp) await invoke("open_repository");
  else window.open("https://github.com/chungtran4078/ObjectBoxBrowser");
}

/** A file given on the command line. */
export const launchFile = async () => (inApp ? invoke<string | null>("launch_file") : null);

export function setTitle(title: string) {
  document.title = title;
  if (inApp) void getCurrentWindow().setTitle(title);
}

export function onMenu(run: (id: string) => void): () => void {
  if (!inApp) return () => {};
  const stop = listen<string>("menu", (event) => run(event.payload));
  return () => void stop.then((f) => f());
}

export function onFileDrop(over: (active: boolean) => void, drop: (path: string) => void): () => void {
  if (!inApp) return () => {};
  const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
    over(payload.type === "enter" || payload.type === "over");
    if (payload.type === "drop" && payload.paths[0]) drop(payload.paths[0]);
  });
  return () => void stop.then((f) => f());
}
