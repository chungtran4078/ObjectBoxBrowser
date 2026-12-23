import { type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./icons";
import { useLatest } from "./ui";

export interface Option<T extends string> {
  value: T;
  text: string;
  icon?: ReactNode;
}

/** Replaces the select element, which every system draws in its own style. */
export function Select<T extends string>(props: {
  label: string;
  value: T;
  options: Option<T>[];
  onChange: (value: T) => void;
}) {
  const { options, value } = props;
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  /** Position of the marked option while the list is open. */
  const [marked, setMarked] = useState<number | null>(null);
  const typed = useRef({ text: "", at: 0 });
  const open = marked !== null;
  const chosen = options.findIndex((option) => option.value === value);

  const show = () => setMarked(Math.max(0, chosen));
  const close = useLatest(() => setMarked(null));
  const choose = (index: number) => {
    setMarked(null);
    if (options[index] && index !== chosen) props.onChange(options[index].value);
  };

  useLayoutEffect(() => {
    const from = button.current?.getBoundingClientRect();
    if (!open || !from || !list.current) return;
    const below = innerHeight - from.bottom - 12;
    const above = from.top - 12;
    const up = below < Math.min(200, list.current.scrollHeight) && above > below;
    const style = list.current.style;
    style.width = `${from.width}px`;
    style.left = `${from.left}px`;
    style.maxHeight = `${Math.min(300, up ? above : below)}px`;
    if (up) style.bottom = `${innerHeight - from.top + 4}px`;
    else style.top = `${from.bottom + 4}px`;
  }, [open]);
  useLayoutEffect(() => {
    if (open) list.current?.querySelector(".on")?.scrollIntoView({ block: "nearest" });
  }, [open, marked]);
  useEffect(() => {
    if (!open) return;
    // Closes only the list and not the panel around it, which listens on the document.
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      close.current();
    };
    const resize = () => close.current();
    addEventListener("keydown", key, true);
    addEventListener("resize", resize);
    return () => {
      removeEventListener("keydown", key, true);
      removeEventListener("resize", resize);
    };
  }, [open, close]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const last = options.length - 1;
    const from = marked ?? Math.max(0, chosen);
    const target = {
      ArrowDown: Math.min(last, open ? from + 1 : from),
      ArrowUp: Math.max(0, open ? from - 1 : from),
      Home: 0,
      End: last,
    }[e.key];
    if (target !== undefined) {
      e.preventDefault();
      setMarked(target);
    } else if (open && (e.key === "Enter" || (e.key === " " && !typed.current.text))) {
      e.preventDefault();
      choose(from);
    } else if (e.key === "Tab") {
      setMarked(null);
    } else if (e.key.length === 1 && e.key !== " ") {
      e.preventDefault();
      const now = performance.now();
      const text = (now - typed.current.at < 800 ? typed.current.text : "") + e.key.toLowerCase();
      typed.current = { text, at: now };
      const found = options.findIndex((option) => option.text.toLowerCase().startsWith(text));
      if (found >= 0) setMarked(found);
    }
  };

  return (
    <>
      <button
        type="button"
        ref={button}
        className={`field select${open ? " open" : ""}`}
        role="combobox"
        aria-label={props.label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={id}
        aria-activedescendant={open ? `${id}-${marked}` : undefined}
        onClick={() => {
          typed.current.text = "";
          open ? setMarked(null) : show();
        }}
        onKeyDown={onKeyDown}
      >
        {options[chosen]?.icon}
        <span className="grow cut">{options[chosen]?.text}</span>
        <Icon name="down" />
      </button>
      {open &&
        createPortal(
          <>
            <div className="veil over" onPointerDown={() => setMarked(null)} />
            <div className="options" id={id} role="listbox" aria-label={props.label} ref={list}>
              {options.map((option, i) => (
                <div
                  key={option.value}
                  id={`${id}-${i}`}
                  role="option"
                  aria-selected={i === chosen}
                  className={i === marked ? "on" : ""}
                  // Keeps the focus on the button.
                  onPointerDown={(e) => e.preventDefault()}
                  onPointerMove={() => i !== marked && setMarked(i)}
                  onClick={() => choose(i)}
                >
                  {option.icon}
                  <span className="grow cut">{option.text}</span>
                  {i === chosen && <Icon name="check" />}
                </div>
              ))}
            </div>
          </>,
          document.body,
        )}
    </>
  );
}
