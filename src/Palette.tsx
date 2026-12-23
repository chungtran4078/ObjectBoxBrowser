import { type ReactElement, useEffect, useRef, useState } from "react";
import { t } from "./i18n";
import { Icon, type IconName } from "./icons";
import { composing, Dialog } from "./ui";

export interface Target {
  icon: IconName | ReactElement;
  text: string;
  hint: string;
  /** Also searched, but not shown. */
  more?: string;
  run: () => void;
}

/** Best matches first: from the start, from the start of a word, anywhere. */
function rank(target: Target, find: string): number {
  const text = target.text.toLowerCase();
  if (text.startsWith(find)) return 0;
  const at = text.indexOf(find);
  if (at > 0) return /[^\p{L}\p{N}]/u.test(text[at - 1]) || /\p{Lu}/u.test(target.text[at]) ? 1 : 2;
  return target.more?.toLowerCase().includes(find) ? 3 : 4;
}

export function Palette(props: { targets: Target[]; onClose: () => void }) {
  const [text, setText] = useState("");
  const [chosen, setChosen] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const find = text.trim().toLowerCase();
  const found = props.targets
    .map((target) => ({ target, rank: find ? rank(target, find) : 0 }))
    .filter((entry) => entry.rank < 4)
    .sort((a, b) => a.rank - b.rank)
    .slice(0, 100)
    .map((entry) => entry.target);
  const index = Math.min(chosen, Math.max(0, found.length - 1));
  useEffect(() => {
    list.current?.querySelector(".on")?.scrollIntoView({ block: "nearest" });
  }, [index]);
  const run = (target?: Target) => {
    if (!target) return;
    props.onClose();
    target.run();
  };
  return (
    <Dialog label={t.goTo} className="pal" onClose={props.onClose}>
      <input
        className="field"
        autoFocus
        role="combobox"
        aria-expanded="true"
        aria-controls="targets"
        aria-activedescendant={found.length ? `target-${index}` : undefined}
        placeholder={t.goToHint}
        aria-label={t.goToHint}
        value={text}
        spellCheck={false}
        autoCorrect="off"
        autoCapitalize="off"
        onChange={(e) => {
          setText(e.target.value);
          setChosen(0);
        }}
        onKeyDown={(e) => {
          if (composing(e.nativeEvent)) return;
          const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
          if (by && found.length) {
            e.preventDefault();
            setChosen((index + by + found.length) % found.length);
          } else if (e.key === "Enter") {
            e.preventDefault();
            run(found[index]);
          }
        }}
      />
      <div className="list" id="targets" role="listbox" aria-label={t.results} ref={list}>
        {found.map((target, i) => (
          <button
            type="button"
            role="option"
            tabIndex={-1}
            id={`target-${i}`}
            aria-selected={i === index}
            className={i === index ? "on" : ""}
            key={`${target.hint}/${target.text}/${i}`}
            onClick={() => run(target)}
          >
            {typeof target.icon === "string" ? <Icon name={target.icon} /> : target.icon}
            <span className="grow cut">{target.text}</span>
            <span className="dim">{target.hint}</span>
          </button>
        ))}
        {!found.length && <p className="empty">{t.nothingMatches}</p>}
      </div>
    </Dialog>
  );
}
