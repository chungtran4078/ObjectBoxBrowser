import { type ReactNode, type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { failure } from "./api";
import { t } from "./i18n";
import { Icon, type IconName } from "./icons";

/** Keeps the latest function without running effects again. */
export function useLatest<T>(value: T): RefObject<T> {
  const ref = useRef(value);
  useLayoutEffect(() => {
    ref.current = value;
  });
  return ref;
}

export function IconButton(props: {
  icon: IconName;
  title: string;
  onClick: (at: HTMLElement) => void;
  on?: boolean;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className={`icon${props.on ? " on" : ""}`}
      title={props.title}
      aria-label={props.title}
      disabled={props.disabled}
      onClick={(e) => props.onClick(e.currentTarget)}
    >
      <Icon name={props.icon} />
    </button>
  );
}

export function Button(props: {
  icon?: IconName;
  children: ReactNode;
  onClick: (at: HTMLElement) => void;
  primary?: boolean;
  /** For what cannot be undone easily. */
  danger?: boolean;
  on?: boolean;
  disabled?: boolean;
  title?: string;
}) {
  return (
    <button
      type="button"
      className={`btn${props.primary ? " go" : ""}${props.danger ? " danger" : ""}${props.on ? " on" : ""}`}
      disabled={props.disabled}
      title={props.title}
      onClick={(e) => props.onClick(e.currentTarget)}
    >
      {props.icon && <Icon name={props.icon} />}
      {props.children}
    </button>
  );
}

export function Choice<T extends string | boolean>(props: {
  label: string;
  value: T;
  options: [T, ReactNode][];
  onChange: (value: T) => void;
}) {
  return (
    <div className="seg" role="group" aria-label={props.label}>
      {props.options.map(([value, text]) => (
        <button
          type="button"
          key={String(value)}
          aria-pressed={value === props.value}
          onClick={() => props.onChange(value)}
        >
          {text}
        </button>
      ))}
    </div>
  );
}

export function Search(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  className?: string;
}) {
  return (
    <input
      className={`field ${props.className ?? ""}`}
      type="search"
      placeholder={props.label}
      aria-label={props.label}
      value={props.value}
      spellCheck={false}
      autoComplete="off"
      autoCorrect="off"
      autoCapitalize="off"
      onChange={(e) => props.onChange(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === "Escape" && props.value && !composing(e.nativeEvent)) {
          e.stopPropagation();
          e.preventDefault();
          props.onChange("");
        }
      }}
    />
  );
}

/** A panel next to the element that opened it. */
export function Popover(props: {
  at: HTMLElement;
  /** Where the mouse was, for a menu. */
  point?: { x: number; y: number };
  onClose: () => void;
  label: string;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useLatest(props.onClose);
  useLayoutEffect(() => {
    const panel = ref.current;
    if (!panel) return;
    const place = () => {
      const { point } = props;
      const from = point ? { left: point.x, bottom: point.y - 4 } : props.at.getBoundingClientRect();
      panel.style.maxHeight = `${innerHeight - 16}px`;
      panel.style.left = `${Math.max(8, Math.min(from.left, innerWidth - panel.offsetWidth - 8))}px`;
      panel.style.top = `${Math.max(8, Math.min(from.bottom + 6, innerHeight - panel.offsetHeight - 8))}px`;
    };
    place();
    const resized = new ResizeObserver(place);
    resized.observe(panel);
    if (!panel.contains(document.activeElement)) {
      panel.querySelector<HTMLElement>("input, button")?.focus({ preventScroll: true });
    }
    return () => resized.disconnect();
  }, [props.at, props.point]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || composing(e)) return;
      e.preventDefault();
      e.stopPropagation();
      close.current();
    };
    document.addEventListener("keydown", key, true);
    const at = props.at;
    return () => {
      document.removeEventListener("keydown", key, true);
      // Only if the focus was inside, which is now gone.
      if (document.activeElement !== document.body) return;
      // A cell cannot have the focus, but its grid can.
      const target = at.tabIndex >= 0 ? at : at.closest<HTMLElement>("[tabindex]");
      target?.focus({ preventScroll: true });
    };
  }, [props.at, close]);
  return (
    <>
      <div className="veil" onPointerDown={() => props.onClose()} onContextMenu={(e) => e.preventDefault()} />
      <div className="pop" ref={ref} role="dialog" aria-label={props.label}>
        {props.children}
      </div>
    </>
  );
}

/** Which popover is open, and next to what. */
export interface Anchor<T = string> {
  at: HTMLElement;
  point?: { x: number; y: number };
  show: T;
}

export function Dialog(props: {
  label: string;
  onClose: () => void;
  children: ReactNode;
  className?: string;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className={`dialog ${props.className ?? ""}`}
      aria-label={props.label}
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
      onPointerDown={(e) => e.target === ref.current && props.onClose()}
    >
      <div className="inside">{props.children}</div>
    </dialog>
  );
}

/** Asks before something gets lost. */
export function Confirm(props: {
  title: string;
  text: string;
  action: string;
  back: string;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Dialog label={props.title} className="small" onClose={props.onClose}>
      <header>
        <h2 className="grow">{props.title}</h2>
      </header>
      <p className="note dim">{props.text}</p>
      <footer>
        <span className="grow" />
        <Button onClick={props.onClose}>{props.back}</Button>
        <Button danger onClick={props.onConfirm}>
          {props.action}
        </Button>
      </footer>
    </Dialog>
  );
}

export const Spinner = () => <span className="spin" role="status" aria-label={t.working} />;

/** True while an input method composes text. Its Enter and Escape are not for the app. */
export const composing = (e: KeyboardEvent) => e.isComposing || e.keyCode === 229;

interface Message {
  text: string;
  bad?: boolean;
  action?: { label: string; run: () => void };
}

let show: (message: Message) => void = () => {};
export const toast = (text: string, action?: Message["action"]) => show({ text, action });
/** Shows an error, unless the user caused it by cancelling. */
export const report = (error: unknown) => {
  const { message, cancelled } = failure(error);
  if (!cancelled) show({ text: message, bad: true });
};

export function Toaster() {
  const [message, setMessage] = useState<Message | null>(null);
  useEffect(() => {
    show = setMessage;
  }, []);
  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => setMessage(null), message.bad || message.action ? 7000 : 2600);
    return () => clearTimeout(timer);
  }, [message]);
  return (
    <div className="toasts" role="status">
      {message && (
        <div className="toast">
          <Icon name={message.bad ? "info" : "check"} />
          <span>{message.text}</span>
          {message.action && (
            <button
              type="button"
              className="act"
              onClick={() => {
                message.action?.run();
                setMessage(null);
              }}
            >
              {message.action.label}
            </button>
          )}
          <button type="button" className="shut" aria-label={t.close} onClick={() => setMessage(null)}>
            <Icon name="x" />
          </button>
        </div>
      )}
    </div>
  );
}

/** Loads something again whenever a key changes, and ignores outdated answers. */
export function useLoaded<T>(load: () => Promise<T>, keys: unknown[]) {
  const [state, setState] = useState<{ value?: T; error?: string; loading: boolean }>({ loading: true });
  const latest = useLatest(load);
  useEffect(() => {
    let current = true;
    setState((old) => ({ ...old, loading: true }));
    latest.current().then(
      (value) => current && setState({ value, loading: false }),
      (error) => {
        const { message, cancelled } = failure(error);
        if (current && !cancelled) setState({ error: message, loading: false });
      },
    );
    return () => {
      current = false;
    };
  }, keys);
  return state;
}
