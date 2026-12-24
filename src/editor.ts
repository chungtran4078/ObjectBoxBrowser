import {
  acceptCompletion,
  autocompletion,
  closeBrackets,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { sql, SQLDialect, SQLite } from "@codemirror/lang-sql";
import { bracketMatching, HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { type Extension, Prec } from "@codemirror/state";
import { drawSelection, EditorView, highlightSpecialChars, keymap, lineNumbers, placeholder } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import type { Entity } from "./api";
import { t } from "./i18n";
import { quoteName } from "./sql";

const KEYWORDS =
  "all and as asc between by case cast collate cross current_date current_time current_timestamp desc distinct else " +
  "end escape except exists filter first from full glob group having in inner intersect is join last left like limit " +
  "materialized natural not null nulls offset on or order outer over partition recursive right select set then union " +
  "update using values when where window with";

/** Offers only what the app can run, and does not quote names because of capital letters. */
const DIALECT = SQLDialect.define({ ...SQLite.spec, keywords: KEYWORDS, caseInsensitiveIdentifiers: true });

const FUNCTIONS =
  "abs avg coalesce count date datetime group_concat hex ifnull iif instr json_array_length json_each json_extract " +
  "json_group_array json_type julianday length lower ltrim max min nullif printf quote random replace round rtrim " +
  "strftime substr sum time total trim typeof unicode unixepoch upper row_number rank dense_rank lag lead";

const colors = HighlightStyle.define([
  { tag: tags.keyword, color: "var(--num)", fontWeight: "600" },
  { tag: [tags.string, tags.special(tags.string)], color: "var(--date)" },
  { tag: [tags.number, tags.bool, tags.null], color: "var(--bool)" },
  { tag: [tags.lineComment, tags.blockComment], color: "var(--faint)", fontStyle: "italic" },
  { tag: tags.standard(tags.name), color: "var(--json)" },
]);

/** Columns of the entities that the statement mentions, and functions. */
function complete(entities: Entity[]) {
  const functions = FUNCTIONS.split(" ").map((name) => ({
    label: name,
    type: "function",
    apply: `${name}(`,
    boost: -1,
  }));
  return (context: CompletionContext): CompletionResult | null => {
    const word = context.matchBefore(/[\w$]*/);
    if (!word || (word.from === word.to && !context.explicit)) return null;
    // After a dot, the SQL package knows the columns of that table.
    if (context.state.sliceDoc(word.from - 1, word.from) === ".") return null;
    const text = context.state.doc.toString().toLowerCase();
    const columns = new Map<string, string>();
    for (const entity of entities) {
      if (!text.includes(entity.name.toLowerCase())) continue;
      for (const column of entity.columns) {
        const known = columns.get(column.name);
        columns.set(column.name, known ? `${known}, ${entity.name}` : entity.name);
      }
    }
    const options = [...columns].map(([name, detail]) => ({
      label: name,
      detail,
      type: "property",
      apply: quoteName(name),
      boost: 1,
    }));
    return { from: word.from, options: [...options, ...functions], validFor: /^[\w$]*$/ };
  };
}

export function editorSetup(entities: Entity[], run: () => void, changed: (text: string) => void): Extension {
  const schema = Object.fromEntries(entities.map((e) => [e.name, e.columns.map((c) => c.name)]));
  return [
    lineNumbers(),
    highlightSpecialChars(),
    history(),
    drawSelection(),
    bracketMatching(),
    closeBrackets(),
    autocompletion({ icons: false }),
    sql({ dialect: DIALECT, schema, upperCaseKeywords: true }),
    DIALECT.language.data.of({ autocomplete: complete(entities) }),
    syntaxHighlighting(colors),
    placeholder("SELECT * FROM …"),
    EditorView.contentAttributes.of({ "aria-label": t.sqlEditor, spellcheck: "false", autocorrect: "off" }),
    EditorView.updateListener.of((update) => update.docChanged && changed(update.state.doc.toString())),
    Prec.highest(
      keymap.of([
        {
          key: "Mod-Enter",
          run: () => {
            run();
            return true;
          },
        },
        { key: "Tab", run: acceptCompletion },
      ]),
    ),
    keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
  ];
}
