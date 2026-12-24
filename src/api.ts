// Requests to the Rust side. See `Request` in crates/obx-app/src/lib.rs.
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { translateError } from "./i18n/errors";

export type Kind = "number" | "bool" | "date" | "datenano" | "text" | "list" | "bytes";

export interface Column {
  name: string;
  /** Null for computed columns of a query. */
  kind: Kind | null;
  id: boolean;
  /** Can be edited. For IDs: can be chosen for new records. */
  editable: boolean;
}

export interface Entity {
  name: string;
  original: string;
  empty: boolean;
  /** Why no record can be changed. */
  locked: "sync" | "time_series" | null;
  /** Records can be deleted, but not updated. */
  fixed: boolean;
  columns: Column[];
}

export interface Opened {
  session: number;
  path: string;
  size: number;
  version: number;
  label: string;
  state: unknown;
  entities: Entity[];
}

/** A value as crates/obx-app/src/cell.rs writes it. */
export type Cell =
  | null
  | boolean
  | number
  | string
  | { num: string }
  | { text: string; size: number }
  | { keys: [string, number | null][]; more: number; size: number }
  | { items: number; size: number }
  | { hex: string; size: number };

export type Operator =
  | "contains"
  | "equals"
  | "differs"
  | "greater"
  | "less"
  | "is_null"
  | "is_not_null";

export interface Finished {
  /** Only for queries. */
  columns?: Column[];
  rows: number;
  ms: number;
  cut: boolean;
  slow: boolean;
  /** What an UPDATE would change. The file does not have it yet. */
  updated?: Updated[];
}

export interface Updated {
  /** Position of the entity. */
  entity: number;
  id: string;
  /** Position of the column, the new value as in `Change.set`, and whether the file has it already. */
  set: [number, string | null, boolean][];
}

export interface FileEntry {
  path: string;
  label: string;
  pinned: boolean;
  size: number;
  openedAt: number;
  missing: boolean;
}

export interface QueryEntry {
  id: number;
  path: string;
  sql: string;
  name: string;
  starred: boolean;
  ranAt: number;
  runs: number;
  ms: number | null;
  rows: number | null;
  error: string | null;
}

export interface FoundFile {
  path: string;
  entities: number;
  size: number;
  modified: number;
}

export interface Folder {
  path: string;
  scannedAt: number;
  result: { found: FoundFile[]; denied: string[]; folders: number; stopped: boolean };
}

export interface ExportOptions {
  format: "csv" | "json" | "json_lines";
  columns: number[] | null;
  isoDates: boolean;
  separator: string;
  header: boolean;
  bom: boolean;
  expandJson: boolean;
}

export interface Failure {
  message: string;
  offset?: number;
  cancelled?: boolean;
  /** The key of the change that failed. */
  change?: string;
}

export type OnEvent = (event: any) => void;
export type Request = { cmd: string } & Record<string, unknown>;

export function failure(error: unknown): Failure {
  const found = error && typeof error === "object" && "message" in error ? (error as Failure) : { message: String(error) };
  return { ...found, message: translateError(found.message) };
}

/** Runs a request. Rejects with a `Failure`. */
export async function call<T = null>(request: Request, onEvent?: OnEvent): Promise<T> {
  // Tauri may deliver events after the answer, which already has the final state.
  let settled = false;
  try {
    return await send<T>(request, (event) => settled || onEvent?.(event));
  } finally {
    settled = true;
  }
}

async function send<T>(request: Request, onEvent: OnEvent): Promise<T> {
  if (isTauri()) {
    const events = new Channel<unknown>();
    events.onmessage = onEvent;
    return invoke<T>("request", { body: JSON.stringify(request), events });
  }
  if (import.meta.env.DEV) return callDevServer<T>(request, onEvent);
  throw { message: "This page only works inside the app." } satisfies Failure;
}

async function callDevServer<T>(request: Request, onEvent: OnEvent): Promise<T> {
  const response = await fetch("/api", { method: "POST", body: JSON.stringify(request) });
  if (!response.ok || !response.body) throw { message: `Dev server: ${response.status}` };
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  for (let rest = ""; ; ) {
    const { done, value } = await reader.read();
    if (done) throw { message: "Dev server: no answer" };
    const lines = (rest + value).split("\n");
    rest = lines.pop() ?? "";
    for (const line of lines) {
      const message = JSON.parse(line);
      if ("ok" in message) return message.ok;
      if ("error" in message) throw message.error;
      onEvent(message.event);
    }
  }
}

let jobs = 0;
/** A name for work that can be cancelled. Unique across reloads of the page. */
export const newJob = () => `${Date.now().toString(36)}-${++jobs}`;
export const cancel = (job: string) => void call({ cmd: "cancel", job }).catch(() => {});
