// Tables in notes (docs/SPEC.md, "Notes", Formatting): a Markdown table
//
//   | Host | Port |
//   | ---- | ---: |
//   | db   | 5432 |
//
// is drawn as a table while the cursor is elsewhere, and shown as its text
// while the cursor is in it, so it is edited as plain text. The file keeps
// the text. Every row starts with `|`, which keeps text that merely
// contains a pipe from turning into a table.
import { StateField, type EditorState, type Extension, type Range, type Text } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import { inCodeBlock } from "./markdown";

/** A row: `|` first, after at most three spaces. */
const ROW = /^ {0,3}\|/;
/** The row under the header: cells of dashes, with `:` for alignment. */
const DELIMITER = /^ {0,3}\|(?:\s*:?-+:?\s*\|)+\s*:?-*:?\s*$/;

type Align = "left" | "center" | "right" | null;

/** A table in the text. */
export interface Table {
  from: number;
  to: number;
  /** The header's line number. */
  firstLine: number;
  header: string[];
  align: Align[];
  rows: string[][];
}

/** The cells of a row: split at `|` (not `\|`), the outer pipes dropped. */
export function cells(row: string): string[] {
  const parts: string[] = [];
  let cell = "";
  const text = row.trim();
  for (let i = 0; i < text.length; i += 1) {
    if (text[i] === "\\" && text[i + 1] === "|") {
      cell += "|";
      i += 1;
    } else if (text[i] === "|") {
      parts.push(cell);
      cell = "";
    } else {
      cell += text[i];
    }
  }
  parts.push(cell);
  // The leading `|` leaves an empty first part; a trailing one, an empty last.
  if (parts[0].trim() === "") parts.shift();
  if (parts.length > 0 && parts[parts.length - 1].trim() === "" && text.endsWith("|") && !text.endsWith("\\|")) parts.pop();
  return parts.map((part) => part.trim());
}

function alignment(cell: string): Align {
  const left = cell.startsWith(":");
  const right = cell.endsWith(":");
  return left && right ? "center" : right ? "right" : left ? "left" : null;
}

/** The tables in `doc`: a header row, a delimiter row, then rows. */
export function findTables(doc: Text): Table[] {
  const tables: Table[] = [];
  for (let n = 1; n < doc.lines; n += 1) {
    const head = doc.line(n);
    const delimiter = doc.line(n + 1);
    if (!ROW.test(head.text) || !DELIMITER.test(delimiter.text) || inCodeBlock(doc, n)) continue;
    const header = cells(head.text);
    const align = cells(delimiter.text).map(alignment);
    if (header.length === 0) continue;
    let last = n + 1;
    const rows: string[][] = [];
    while (last < doc.lines && ROW.test(doc.line(last + 1).text)) {
      last += 1;
      rows.push(cells(doc.line(last).text));
    }
    tables.push({ from: head.from, to: doc.line(last).to, firstLine: n, header, align, rows });
    n = last;
  }
  return tables;
}

/** `code`, **bold**, *italic* and ~~struck~~ in a cell; the rest as text. */
const CELL_INLINE = /(`+)([^`]+?)\1|\*\*([^*]+)\*\*|\*([^*\s][^*]*)\*|~~([^~]+)~~/g;

function fillCell(element: HTMLElement, text: string) {
  let at = 0;
  for (const match of text.matchAll(CELL_INLINE)) {
    const index = match.index ?? 0;
    if (index > at) element.append(text.slice(at, index));
    const [tag, inner] = match[1]
      ? ["code", match[2]]
      : match[3]
        ? ["strong", match[3]]
        : match[4]
          ? ["em", match[4]]
          : ["s", match[5]];
    const span = document.createElement(tag);
    span.textContent = inner;
    element.append(span);
    at = index + match[0].length;
  }
  if (at < text.length) element.append(text.slice(at));
}

class TableWidget extends WidgetType {
  constructor(readonly table: Table) {
    super();
  }
  eq(other: TableWidget) {
    return JSON.stringify(other.table) === JSON.stringify(this.table);
  }
  toDOM(view: EditorView) {
    const wrap = document.createElement("div");
    wrap.className = "md-table";
    const table = document.createElement("table");
    const columns = Math.max(this.table.header.length, ...this.table.rows.map((row) => row.length));
    const addRow = (parent: HTMLElement, values: string[], tag: "th" | "td", line: number) => {
      const tr = document.createElement("tr");
      tr.dataset.line = String(line);
      for (let i = 0; i < columns; i += 1) {
        const cell = document.createElement(tag);
        const align = this.table.align[i];
        if (align) cell.style.textAlign = align;
        fillCell(cell, values[i] ?? "");
        tr.append(cell);
      }
      parent.append(tr);
    };
    const head = document.createElement("thead");
    addRow(head, this.table.header, "th", this.table.firstLine);
    const body = document.createElement("tbody");
    // Body rows start two lines down, under the delimiter row.
    this.table.rows.forEach((row, i) => addRow(body, row, "td", this.table.firstLine + 2 + i));
    table.append(head, body);
    wrap.append(table);
    wrap.title = "Click to edit the table";
    // A click puts the cursor at the end of the clicked row's line, which
    // shows the table as text there.
    wrap.addEventListener("mousedown", (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      const row = event.target instanceof Element ? event.target.closest("tr") : null;
      const number = Number(row?.dataset.line ?? this.table.firstLine);
      const line = view.state.doc.line(Math.min(Math.max(number, 1), view.state.doc.lines));
      view.dispatch({ selection: { anchor: line.to }, scrollIntoView: true });
      view.focus();
    });
    return wrap;
  }
  ignoreEvent() {
    return false;
  }
}

const rawRow = Decoration.line({ class: "md-table-raw" });
const rawDelimiter = Decoration.line({ class: "md-table-raw md-table-delimiter" });

function build(state: EditorState): DecorationSet {
  const ranges: Range<Decoration>[] = [];
  const selection = state.selection.ranges;
  for (const table of findTables(state.doc)) {
    const editing = selection.some((range) => range.from <= table.to && range.to >= table.from);
    if (!editing) {
      ranges.push(Decoration.replace({ widget: new TableWidget(table), block: true }).range(table.from, table.to));
      continue;
    }
    const last = state.doc.lineAt(table.to).number;
    for (let n = table.firstLine; n <= last; n += 1) {
      ranges.push((n === table.firstLine + 1 ? rawDelimiter : rawRow).range(state.doc.line(n).from));
    }
  }
  return Decoration.set(ranges, true);
}

/** Tables drawn as tables, for the formatting setting. A state field, since
 * a decoration that replaces whole lines cannot come from a view plugin. */
export function markdownTables(): Extension {
  return StateField.define<DecorationSet>({
    create: build,
    update: (value, tr) => (tr.docChanged || tr.selection ? build(tr.state) : value),
    provide: (field) => EditorView.decorations.from(field),
  });
}
