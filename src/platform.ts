// What the window system offers. Falls back to browser features during development.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { LANGUAGES, language, matching, t } from "./i18n";

export const isMac = navigator.userAgent.includes("Mac");
export const modifier = isMac ? "⌘" : "Ctrl+";
const inApp = isTauri();

const ask = (text: string, initial?: string) => window.prompt(text, initial) || null;

export async function chooseFile(): Promise<string | null> {
  if (!inApp) return ask("Path of the file");
  return open({
    title: t.openDatabase,
    filters: [
      { name: t.database, extensions: ["mdb"] },
      { name: t.allFiles, extensions: ["*"] },
    ],
  });
}

export async function chooseFolder(): Promise<string | null> {
  if (!inApp) return ask("Path of the folder");
  return open({ title: t.scanFolder, directory: true });
}

export async function chooseTarget(name: string): Promise<string | null> {
  if (!inApp) return ask("Save as", name);
  const extension = name.split(".").pop() ?? "";
  return save({ defaultPath: name, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] });
}

export async function chooseLibrary(): Promise<string | null> {
  if (!inApp) return ask("Path of libobjectbox");
  return open({
    title: t.library,
    filters: [
      { name: t.library, extensions: ["dylib", "so", "dll"] },
      { name: t.allFiles, extensions: ["*"] },
    ],
  });
}

/** Where ObjectBox offers its library. */
export async function openLibraryPage() {
  if (inApp) await invoke("open_library_page");
  else window.open("https://github.com/objectbox/objectbox-c/releases");
}

/** Runs when the user closes the window or quits. The app waits for `quit` as the answer. */
export function onQuit(run: () => void): () => void {
  if (!inApp) return () => {};
  const stop = listen("quit", run);
  return () => void stop.then((f) => f());
}
/** Lets the system ask first when the user quits in the Dock or logs out of macOS. */
export const setUnsaved = async (unsaved: boolean) => void (inApp && (await invoke("set_unsaved", { unsaved })));
/** `now` is false if the user has to decide first. */
export const quit = async (now: boolean) => void (inApp && (await invoke("quit", { now })));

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

/** The page with the installers of the newest version. */
export async function openReleases() {
  if (inApp) await invoke("open_releases");
  else window.open("https://github.com/chungtran4078/ObjectBoxBrowser/releases/latest");
}

/** The licenses of the libraries, a file that comes with the app. */
export async function openLicenses() {
  if (inApp) await invoke("open_licenses");
  else window.open("https://github.com/chungtran4078/ObjectBoxBrowser/blob/main/THIRD_PARTY_LICENSES.txt");
}

/** A file given on the command line. */
export const launchFile = async () => (inApp ? invoke<string | null>("launch_file") : null);

export function setTitle(title: string) {
  document.title = title;
  if (inApp) void getCurrentWindow().setTitle(title);
}

/** The language of the system, if the app has it. */
export async function systemLanguage() {
  const code = inApp ? await invoke<string | null>("system_language") : null;
  return matching(code ? [code] : navigator.languages);
}

/** Null follows the system. */
export const setWindowTheme = async (theme: "light" | "dark" | null) =>
  void (inApp && (await getCurrentWindow().setTheme(theme)));

/** Shows the menu bar in the current language and with the current choices. */
export async function updateMenu(theme: string) {
  if (!inApp) return;
  const choices = {
    language: Object.entries(LANGUAGES).map(([code, { name }]) => [`language:${code}`, name, code === language]),
    appearance: Object.entries(t.themes).map(([id, name]) => [`theme:${id}`, name, id === theme]),
  };
  await invoke("set_menu", { texts: t.menu, choices });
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
