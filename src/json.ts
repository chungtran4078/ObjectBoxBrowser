// JSON that keeps every digit. JSON.parse would round large numbers.
export type Node =
  | { type: "object"; items: [string, Node][] }
  | { type: "array"; items: Node[] }
  | { type: "string"; text: string }
  | { type: "literal"; text: string };

const TOKENS = /"(?:[^"\\]|\\.)*"|[[\]{}:,]|[^\s[\]{}:,"]+/g;
const MAX_DEPTH = 500;

/** Null if the text is not a JSON object or array. */
export function parse(text: string): Node | null {
  if (!/^\s*[[{]/.test(text)) return null;
  try {
    JSON.parse(text);
  } catch {
    return null;
  }
  const tokens = text.match(TOKENS) ?? [];
  let at = 0;
  const value = (depth: number): Node => {
    if (depth > MAX_DEPTH) throw new Error("too deep");
    const token = tokens[at++];
    if (token === "{") {
      const items: [string, Node][] = [];
      while (tokens[at] !== "}") {
        if (tokens[at] === ",") at++;
        const key = JSON.parse(tokens[at]) as string;
        at += 2;
        items.push([key, value(depth + 1)]);
      }
      at++;
      return { type: "object", items };
    }
    if (token === "[") {
      const items: Node[] = [];
      while (tokens[at] !== "]") {
        if (tokens[at] === ",") at++;
        items.push(value(depth + 1));
      }
      at++;
      return { type: "array", items };
    }
    return token[0] === '"' ? { type: "string", text: JSON.parse(token) } : { type: "literal", text: token };
  };
  try {
    return value(0);
  } catch {
    return null;
  }
}

export function print(node: Node, indent = ""): string {
  const inner = `${indent}  `;
  switch (node.type) {
    case "string":
      return JSON.stringify(node.text);
    case "literal":
      return node.text;
    case "array":
      if (!node.items.length) return "[]";
      return `[\n${node.items.map((item) => inner + print(item, inner)).join(",\n")}\n${indent}]`;
    case "object":
      if (!node.items.length) return "{}";
      return `{\n${node.items.map(([key, item]) => `${inner}${JSON.stringify(key)}: ${print(item, inner)}`).join(",\n")}\n${indent}}`;
  }
}

/** True if a key or value inside contains the text, which must be in lower case. */
export function contains(node: Node, text: string): boolean {
  switch (node.type) {
    case "array":
      return node.items.some((item) => contains(item, text));
    case "object":
      return node.items.some(([key, item]) => key.toLowerCase().includes(text) || contains(item, text));
    default:
      return node.text.toLowerCase().includes(text);
  }
}
