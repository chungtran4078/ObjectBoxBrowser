import { memo, useContext } from "react";
import type { Cell, Kind } from "./api";
import { bytes, cellDate, digits } from "./format";
import { LanguageContext, t } from "./i18n";

export const isNumeric = (kind: Kind | null, cell: Cell) =>
  kind === "number" || (kind === null && (typeof cell === "number" || (typeof cell === "object" && cell !== null && "num" in cell)));

/** A value on one line. */
export const CellView = memo(function CellView(props: { kind: Kind | null; cell: Cell; utc: boolean }) {
  const { kind, cell } = props;
  useContext(LanguageContext);
  if (cell === null || cell === undefined) return <span className="null">null</span>;
  const date = cellDate(kind, cell, props.utc);
  if (date) {
    return (
      <>
        <span className="day">{date[0]}</span> {date[1]}
      </>
    );
  }
  if (typeof cell === "boolean") return <span className={cell ? "yes" : "no"}>{String(cell)}</span>;
  if (typeof cell === "number") return String(cell);
  // Without a space, an empty text looks like a missing cell.
  if (typeof cell === "string") return cell || <span className="null">{t.emptyText}</span>;
  if ("num" in cell) return digits(cell);
  if ("text" in cell) {
    return (
      <>
        {cell.text}… <span className="size">{bytes(cell.size)}</span>
      </>
    );
  }
  if ("hex" in cell) {
    return (
      <>
        <span className="hex">{cell.hex}</span>
        {cell.hex.length < cell.size * 2 && "…"} <span className="size">{bytes(cell.size)}</span>
      </>
    );
  }
  if ("items" in cell) {
    return (
      <>
        <span className="pill">
          {t.list} <i>{cell.items}</i>
        </span>
        <span className="size">{bytes(cell.size)}</span>
      </>
    );
  }
  return (
    <>
      {cell.keys.map(([key, items]) => (
        <span className="pill" key={key}>
          {key}
          {items !== null && <i> {items}</i>}
        </span>
      ))}
      {cell.more > 0 && <span className="size">+{cell.more}</span>}
      <span className="size">{bytes(cell.size)}</span>
    </>
  );
});
