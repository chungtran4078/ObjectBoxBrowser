import type { Kind } from "./api";
import { t } from "./i18n";

const PATHS = {
  num: (
    <><path d="M4 9h16M4 15h16M10 3 8 21M16 3l-2 18"/></>
  ),
  date: (
    <><rect x="3" y="5" width="18" height="16" rx="3"/><path d="M3 10h18M8 3v4M16 3v4"/></>
  ),
  bool: (
    <><rect x="2" y="7" width="20" height="11" rx="5.5"/><circle cx="16.5" cy="12.500" r="2.500"/></>
  ),
  json: (
    <><path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5a2 2 0 0 0 2 2h1M16 3h1a2 2 0 0 1 2 2v5a2 2 0 0 0 2 2 2 2 0 0 0-2 2v5a2 2 0 0 1-2 2h-1"/></>
  ),
  text: (
    <><path d="M5 6V4h14v2M12 4v16M9 20h6"/></>
  ),
  table: (
    <><rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 10h18M10 10v10"/></>
  ),
  sql: (
    <><path d="m5 8 4 4-4 4M12 17h7"/></>
  ),
  box: (
    <><path d="m12 3 8 4.500v9L12 21l-8-4.500v-9zM4.300 7.700 12 12l7.700-4.300M12 12v9"/></>
  ),
  search: (
    <><circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/></>
  ),
  refresh: (
    <><path d="M20 11a8 8 0 0 0-14.500-3.500L4 9M4 4v5h5M4 13a8 8 0 0 0 14.500 3.500L20 15M20 20v-5h-5"/></>
  ),
  clock: (
    <><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></>
  ),
  filter: (
    <><path d="M4 6h16M7 12h10M10 18h4"/></>
  ),
  cols: (
    <><rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16M15 4v16"/></>
  ),
  out: (
    <><path d="M12 15V4M8 8l4-4 4 4M5 14v4a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-4"/></>
  ),
  x: (
    <><path d="m6 6 12 12M18 6 6 18"/></>
  ),
  up: (
    <><path d="m6 14 6-6 6 6"/></>
  ),
  down: (
    <><path d="m6 10 6 6 6-6"/></>
  ),
  copy: (
    <><rect x="9" y="9" width="11" height="11" rx="2.500"/><path d="M15 9V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h3"/></>
  ),
  star: (
    <><path d="m12 3.500 2.600 5.400 5.900.8-4.300 4.100 1 5.900-5.200-2.800-5.200 2.800 1-5.900L3.500 9.700l5.900-.8z"/></>
  ),
  plus: (
    <><path d="M12 5v14M5 12h14"/></>
  ),
  pencil: (
    <><path d="m4 20 1-4L16 5l3 3L8 19zM14 7l3 3"/></>
  ),
  trash: (
    <><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/></>
  ),
  undo: (
    <><path d="M9 5 4 10l5 5M4 10h10a5 5 0 0 1 0 10h-3"/></>
  ),
  lock: (
    <><rect x="5" y="11" width="14" height="9" rx="2.500"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></>
  ),
  play: (
    <><path d="M7 4.500v15l12-7.500z" fill="currentColor"/></>
  ),
  pin: (
    <><path d="M9 4h6l-1 6 3 3H7l3-3zM12 13v7"/></>
  ),
  eye: (
    <><path d="M3 12s3.500-6 9-6 9 6 9 6-3.500 6-9 6-9-6-9-6M4 4l16 16"/></>
  ),
  all: (
    <><path d="M3 12s3.500-6 9-6 9 6 9 6-3.500 6-9 6-9-6-9-6"/><circle cx="12" cy="12" r="2.500"/></>
  ),
  folder: (
    <><path d="M3 7a2 2 0 0 1 2-2h4l2 2.500h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></>
  ),
  check: (
    <><path d="m5 12 5 5 9-10"/></>
  ),
  more: (
    <><circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/></>
  ),
  info: (
    <><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8v.01"/></>
  ),
  gear: (
    <><path d="M10.2 5.3L10.4 2.7L13.6 2.7L13.8 5.3L15.4 6.0L17.4 4.3L19.7 6.6L18.0 8.6L18.7 10.2L21.3 10.4L21.3 13.6L18.7 13.8L18.0 15.4L19.7 17.4L17.4 19.7L15.4 18.0L13.8 18.7L13.6 21.3L10.4 21.3L10.2 18.7L8.6 18.0L6.6 19.7L4.3 17.4L6.0 15.4L5.3 13.8L2.7 13.6L2.7 10.4L5.3 10.2L6.0 8.6L4.3 6.6L6.6 4.3L8.6 6.0z"/><circle cx="12" cy="12" r="2.800"/></>
  ),
  bytes: (
    <><rect x="4" y="4" width="6" height="7" rx="2"/><rect x="14" y="13" width="6" height="7" rx="2"/><path d="M16 4h2v7M5 13h2v7"/></>
  ),
  list: (
    <><path d="M9 6h11M9 12h11M9 18h11M4.5 6v.01M4.5 12v.01M4.5 18v.01"/></>
  ),
};

export type IconName = keyof typeof PATHS;

export const Icon = ({ name }: { name: IconName }) => (
  <svg viewBox="0 0 24 24" aria-hidden="true">
    {PATHS[name]}
  </svg>
);

const KINDS: Record<Kind, IconName> = {
  number: "num",
  bool: "bool",
  date: "date",
  datenano: "date",
  text: "text",
  list: "list",
  bytes: "bytes",
};

export function KindIcon({ kind }: { kind: Kind | null }) {
  return (
    <span className={`kind ${kind ?? ""}`} title={kind ? t.kinds[kind] : t.computed}>
      <Icon name={kind ? KINDS[kind] : "sql"} />
    </span>
  );
}
