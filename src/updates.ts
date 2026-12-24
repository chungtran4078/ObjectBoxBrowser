// Whether there is a newer release. The only thing that the app asks the network for.

const LATEST = "https://api.github.com/repos/chungtran4078/ObjectBoxBrowser/releases/latest";
const DAY = 86_400_000;

/** What is remembered between starts. */
export interface Updates {
  /** Whether the app may ask on its own. */
  on: boolean;
  /** Time of the last answer. */
  at: number;
  /** The newest version at that time. */
  latest: string;
  /** The version whose message the user closed. */
  closed: string;
}

export const NEVER: Updates = { on: true, at: 0, latest: "", closed: "" };

function parts(version: string) {
  const found = /^v?(\d+)\.(\d+)\.(\d+)$/.exec(version);
  return found && found.slice(1).map(Number);
}

/** False if one of them is not a version. */
export function isNewer(version: string, than: string): boolean {
  const [a, b] = [parts(version), parts(than)];
  if (!a || !b) return false;
  const i = a.findIndex((n, i) => n !== b[i]);
  return i >= 0 && a[i] > b[i];
}

/** A time in the future comes from a wrong clock and does not count. */
export const due = ({ on, at }: Updates, now: number) => on && (now - at >= DAY || at > now);

/** The version to tell the user about. */
export const offered = ({ on, latest, closed }: Updates, current: string) =>
  on && latest !== closed && isNewer(latest, current) ? latest : null;

/** Drafts and pre-releases are not in the answer of GitHub. */
export async function latestVersion(ask: typeof fetch = fetch): Promise<string> {
  const response = await ask(LATEST, { signal: AbortSignal.timeout(10_000) });
  if (!response.ok) throw new Error(`GitHub: ${response.status}`);
  const tag: unknown = (await response.json())?.tag_name;
  if (typeof tag !== "string" || !parts(tag)) throw new Error("GitHub: no version");
  return tag.replace("v", "");
}
