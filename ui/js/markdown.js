import { el } from "./dom.js";

const FENCE = /^\s*(`{3,}|~{3,})\s*([\w+#.-]*)\s*$/;
const HEADING = /^\s{0,3}#{1,6}\s+(.+?)\s*#*$/;
const ITEM = /^(\s*)([-*+•]|\d{1,4}[.)])\s+(.*)$/;
const QUOTE = /^\s{0,3}>\s?/;
const TABLE = /^\s*\|.*\|\s*$/;
const DIVIDER = /^\s{0,3}(?:-{3,}|\*{3,}|_{3,})\s*$/;
const INLINE = new RegExp(
  [
    "(?<ticks>`+)(?<code>[^`][\\s\\S]*?)\\k<ticks>(?!`)",
    "\\[(?<label>[^\\]\\n]+)\\]\\((?<target>(?:[^\\s()]|\\([^\\s()]*\\))+)(?:\\s+\"[^\"\\n]*\")?\\)",
    "(?<url>https?:\\/\\/[^\\s<>\"'`*]+)",
    "\\*\\*(?<strong>[^\\s*][\\s\\S]*?)\\*\\*",
    "(?<![\\p{L}\\p{N}_])__(?<strong2>[^\\s_][\\s\\S]*?)__(?![\\p{L}\\p{N}_])",
    "(?<![\\p{L}\\p{N}*])\\*(?<em>[^\\s*](?:[^*\\n]*[^\\s*])?)\\*(?![\\p{L}\\p{N}*])",
    "(?<![\\p{L}\\p{N}_])_(?<em2>[^\\s_](?:[^_\\n]*[^\\s_])?)_(?![\\p{L}\\p{N}_])",
  ].join("|"),
  "gu",
);

export function safeLink(target) {
  try {
    const url = new URL(target);
    const allowed = url.protocol === "https:" || url.protocol === "http:";
    return allowed && !url.username && !url.password ? url.href : null;
  } catch {
    return null;
  }
}

function trimUrl(raw) {
  let url = raw.replace(/[.,;:!?।'"\]}]+$/u, "");
  while (url.endsWith(")") && url.split(")").length > url.split("(").length) url = url.slice(0, -1);
  return url;
}

function link(href, label) {
  return el("a", { href, title: href, rel: "noopener noreferrer", "data-external": true }, label);
}

function writeInline(parent, text, depth = 0) {
  if (depth > 4) {
    parent.append(text);
    return;
  }
  let position = 0;
  for (const match of text.matchAll(INLINE)) {
    const found = match.groups;
    let node = null;
    let consumed = match[0].length;
    if (found.code !== undefined) {
      node = el("code", {}, found.code);
    } else if (found.label !== undefined) {
      const href = safeLink(found.target);
      if (href) {
        node = link(href, "");
        writeInline(node, found.label.replace(/https?:\/\//g, ""), depth + 4);
      }
    } else if (found.url !== undefined) {
      const url = trimUrl(found.url);
      const href = safeLink(url);
      if (href) {
        node = link(href, url);
        consumed = url.length;
      }
    } else {
      const strong = found.strong ?? found.strong2;
      node = el(strong !== undefined ? "strong" : "em");
      writeInline(node, strong ?? found.em ?? found.em2, depth + 1);
    }
    if (!node) continue;
    parent.append(text.slice(position, match.index), node);
    position = match.index + consumed;
  }
  parent.append(text.slice(position));
}

function closeOpenMarks(text) {
  let settled = text.replace(/(^|[^*])\*$/, "$1");
  const outsideCode = settled.replace(/`[^`]*`/g, "");
  if ((outsideCode.match(/`/g) ?? []).length % 2) return `${settled}\``;
  if ((outsideCode.match(/\*\*/g) ?? []).length % 2) {
    settled = settled.replace(/\s+$/, "");
    return settled.endsWith("**") ? settled.slice(0, -2) : `${settled}**`;
  }
  return settled;
}

function startsBlock(line) {
  if (FENCE.test(line) || HEADING.test(line) || QUOTE.test(line) || TABLE.test(line) || DIVIDER.test(line)) return true;
  const item = ITEM.exec(line);
  return Boolean(item) && (!/^\d/.test(item[2]) || /^1[.)]$/.test(item[2]));
}

export function splitBlocks(text) {
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  const blocks = [];
  let at = 0;
  const take = (type, accept) => {
    const taken = [];
    while (at < lines.length && accept(lines[at], taken.length)) taken.push(lines[at++]);
    blocks.push({ type, source: taken.join("\n") });
  };
  while (at < lines.length) {
    const line = lines[at];
    if (!line.trim()) {
      at += 1;
      continue;
    }
    const fence = FENCE.exec(line);
    if (fence) {
      const body = [];
      at += 1;
      while (at < lines.length && !(lines[at].trim().startsWith(fence[1]) && FENCE.test(lines[at]))) body.push(lines[at++]);
      at += 1;
      blocks.push({ type: "code", source: body.join("\n") });
    } else if (HEADING.test(line)) {
      take("heading", (_, taken) => taken === 0);
    } else if (DIVIDER.test(line)) {
      take("divider", (_, taken) => taken === 0);
    } else if (QUOTE.test(line)) {
      take("quote", (next) => QUOTE.test(next));
    } else if (TABLE.test(line)) {
      take("table", (next) => TABLE.test(next));
    } else if (ITEM.test(line)) {
      take("list", (next, taken) => {
        if (taken === 0 || ITEM.test(next)) return true;
        if (next.trim()) return /^\s+/.test(next) || Boolean(lines[at - 1].trim() && !startsBlock(next));
        const following = lines[at + 1] ?? "";
        return ITEM.test(following) || /^\s{2,}\S/.test(following);
      });
    } else {
      take("paragraph", (next, taken) => Boolean(next.trim()) && (taken === 0 || !startsBlock(next)));
    }
  }
  return blocks;
}

function parseItems(source) {
  const items = [];
  for (const line of source.split("\n")) {
    const match = ITEM.exec(line);
    if (match) {
      const number = Number.parseInt(match[2], 10);
      items.push({ indent: match[1].replace(/\t/g, "    ").length, number: Number.isNaN(number) ? null : number, text: match[3] });
    } else if (line.trim() && items.length) {
      items[items.length - 1].text += `\n${line.trim()}`;
    }
  }
  return items;
}

function buildList(items, start, end) {
  const { indent, number } = items[start];
  const list = el(number === null ? "ul" : "ol", { start: number !== null && number !== 1 ? number : null });
  let at = start;
  while (at < end) {
    const entry = el("li");
    writeInline(entry, items[at].text);
    let next = at + 1;
    while (next < end && items[next].indent > indent + 1) next += 1;
    if (next > at + 1) entry.append(buildList(items, at + 1, next));
    list.append(entry);
    at = next;
  }
  return list;
}

const RULE_CELL = /^:?-+:?$/;

function cellsOf(line) {
  const inside = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  return inside.split(/(?<!\\)\|/).map((cell) => cell.trim().replaceAll("\\|", "|"));
}

function buildTable(source) {
  const lines = source.split("\n").map(cellsOf);
  const titled = lines.length > 1 && lines[1].every((cell) => RULE_CELL.test(cell));
  const width = Math.max(...lines.map((cells) => cells.length));
  const row = (tag) => (cells) => el("tr", {}, ...Array.from({ length: width }, (_, index) => {
    const cell = el(tag, { scope: tag === "th" ? "col" : null });
    writeInline(cell, cells[index] ?? "");
    return cell;
  }));
  const rows = (titled ? lines.slice(2) : lines).map(row("td"));
  return el("div", { class: "table", tabindex: "0", role: "region", "aria-label": "Table" },
    el("table", {}, titled ? el("thead", {}, row("th")(lines[0])) : null, el("tbody", {}, ...rows)));
}

function buildBlock({ type, source }) {
  if (type === "table") return buildTable(source);
  if (type === "code") return el("pre", { tabindex: "0" }, el("code", {}, source));
  if (type === "divider") return el("hr");
  if (type === "list") {
    const items = parseItems(source);
    return buildList(items, 0, items.length);
  }
  const node = el(type === "quote" ? "blockquote" : "p", { class: type === "heading" ? "heading" : null });
  const text = type === "heading" ? HEADING.exec(source)[1] : type === "quote" ? source.replace(/^\s{0,3}>\s?/gm, "") : source;
  text.split("\n").forEach((line, index) => {
    if (index) node.append(el("br"));
    writeInline(node, line);
  });
  return node;
}

export class Prose {
  constructor(root) {
    this.root = root;
    this.drawn = [];
  }

  render(text, streaming) {
    const blocks = splitBlocks(text);
    const last = blocks.at(-1);
    if (streaming && last && last.type !== "code" && last.type !== "table") last.source = closeOpenMarks(last.source);
    let same = 0;
    while (same < blocks.length && same < this.drawn.length) {
      const [next, drawn] = [blocks[same], this.drawn[same]];
      if (next.type !== drawn.type || next.source !== drawn.source) break;
      same += 1;
    }
    while (this.root.children.length > same) this.root.lastChild.remove();
    this.root.append(...blocks.slice(same).map(buildBlock));
    this.drawn = blocks;
  }

  clear() {
    this.root.replaceChildren();
    this.drawn = [];
  }
}
