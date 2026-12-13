// Markdown in notes (docs/SPEC.md, "Notes", Formatting): list and checkbox
// helpers that work on the plain text, and optional formatting drawn over
// it. The text stays the file's text; nothing is converted. Only the line
// kinds below are handled, so no Markdown parser is needed.
import { ChangeSet, EditorSelection, Prec, type ChangeSpec, type EditorState, type Extension, type Line } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  keymap,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";

/** One indent step for lists: a tab, like the Tab key types elsewhere. */
const INDENT = "\t";
const TAB_COLUMNS = 4;

/** `- `, `* `, `+ `, `1. `, `1) `, each optionally followed by `[ ] ` or `[x] `. */
const ITEM = /^([ \t]*)(?:([-*+])|(\d{1,9})([.)]))( +|$)(?:(\[[ xX]\])( +|$))?/;
const HEADING = /^(#{1,6}) /;
const FENCE = /^[ \t]*(```|~~~)/;

/** A list item: its parts as offsets into the line. */
interface Item {
  indent: string;
  /** `-`, `*` or `+`; null for a numbered item. */
  bullet: string | null;
  number: number;
  /** `.` or `)` after the number. */
  delimiter: string;
  /** Where the number or bullet starts and the checkbox `[ ]` starts (or -1). */
  markerFrom: number;
  boxFrom: number;
  checked: boolean;
  /** Where the item's own text starts. */
  textFrom: number;
}

function parseItem(text: string): Item | null {
  const match = ITEM.exec(text);
  // A bullet needs its space (`-` alone may be the start of `--` or `-5`).
  if (!match || match[5] === "") return null;
  const [whole, indent, bullet, digits, delimiter, , box] = match;
  return {
    indent,
    bullet: bullet ?? null,
    number: digits ? Number(digits) : 0,
    delimiter: delimiter ?? "",
    markerFrom: indent.length,
    boxFrom: box ? whole.lastIndexOf(box) : -1,
    checked: box ? box[1] !== " " : false,
    textFrom: whole.length,
  };
}

/** The width of leading whitespace in columns, a tab counting as four. */
function columns(indent: string): number {
  let width = 0;
  for (const char of indent) width = char === "\t" ? width + TAB_COLUMNS - (width % TAB_COLUMNS) : width + 1;
  return width;
}

/** The marker the next item of this list starts with. */
function nextMarker(item: Item): string {
  const marker = item.bullet ?? `${item.number + 1}${item.delimiter}`;
  return `${item.indent}${marker} ${item.boxFrom >= 0 ? "[ ] " : ""}`;
}

/**
 * Numbers for the numbered list that `lineNumber` is in, counting on from its
 * first item, so inserting or moving an item never leaves two 3s. A run of
 * items at one indent goes on across blank lines and deeper lines (sub
 * points) and ends at anything else.
 */
function renumber(state: EditorState, lineNumber: number, firstIsOne = false): ChangeSpec[] {
  const doc = state.doc;
  const item = parseItem(doc.line(lineNumber).text);
  if (!item || item.bullet) return [];
  const level = columns(item.indent);
  const sameRun = (line: Line): "item" | "skip" | "end" => {
    if (line.text.trim() === "") return "skip";
    const other = parseItem(line.text);
    const otherLevel = columns(other ? other.indent : (/^[ \t]*/.exec(line.text)?.[0] ?? ""));
    if (otherLevel > level) return "skip";
    return other && !other.bullet && otherLevel === level ? "item" : "end";
  };
  let start = lineNumber;
  for (let n = lineNumber - 1; n >= 1; n -= 1) {
    const kind = sameRun(doc.line(n));
    if (kind === "end") break;
    if (kind === "item") start = n;
  }
  const changes: ChangeSpec[] = [];
  let expected: number | null = null;
  for (let n = start; n <= doc.lines; n += 1) {
    const line = doc.line(n);
    const kind = sameRun(line);
    if (kind === "end") break;
    if (kind === "skip") continue;
    const current = parseItem(line.text) as Item;
    const wanted: number = expected ?? (firstIsOne && n === lineNumber ? 1 : current.number);
    if (current.number !== wanted) {
      const from = line.from + current.markerFrom;
      changes.push({ from, to: from + String(current.number).length, insert: String(wanted) });
    }
    expected = wanted + 1;
  }
  return changes;
}

/** Applies `changes`, then renumbers the lists at `lines` (positions in the
 * changed text), as one undoable step. */
function dispatchWithNumbers(
  view: EditorView,
  changes: ChangeSpec,
  selection: EditorSelection | { anchor: number } | undefined,
  lines: (state: EditorState) => { line: number; firstIsOne?: boolean }[],
) {
  const first = view.state.update({ changes, selection });
  const after = first.state;
  const seen = new Set<string>();
  const extra: ChangeSpec[] = [];
  for (const { line, firstIsOne } of lines(after)) {
    for (const change of renumber(after, line, firstIsOne)) {
      const key = JSON.stringify(change);
      if (!seen.has(key)) {
        seen.add(key);
        extra.push(change);
      }
    }
  }
  const second = ChangeSet.of(extra, after.doc.length);
  view.dispatch({
    changes: first.changes.compose(second),
    selection: after.selection.map(second),
    userEvent: "input",
    scrollIntoView: true,
  });
}

/**
 * Enter in a list item: the next line starts the same way (`- `, the next
 * number, `- [ ] `). Enter on an empty item ends the list instead.
 */
function continueList(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  if (!range.empty || state.readOnly) return false;
  const line = state.doc.lineAt(range.head);
  const item = parseItem(line.text);
  if (!item || range.head - line.from < item.textFrom) return false;
  if (line.text.slice(item.textFrom).trim() === "") {
    view.dispatch({
      changes: { from: line.from, to: line.to, insert: "" },
      selection: { anchor: line.from },
      userEvent: "delete",
    });
    return true;
  }
  const insert = `\n${nextMarker(item)}`;
  dispatchWithNumbers(view, { from: range.head, insert }, { anchor: range.head + insert.length }, (after) => [
    { line: after.doc.lineAt(range.head + insert.length).number },
  ]);
  return true;
}

/** The list items the selection touches; null if it touches any other line. */
function selectedItems(state: EditorState): Line[] | null {
  const range = state.selection.main;
  const lines: Line[] = [];
  for (let n = state.doc.lineAt(range.from).number; n <= state.doc.lineAt(range.to).number; n += 1) {
    const line = state.doc.line(n);
    if (!parseItem(line.text)) return null;
    lines.push(line);
  }
  return lines;
}

/** Tab in a list item: it becomes a sub point (a numbered one starts at 1).
 * Shift+Tab moves it back out. Elsewhere Tab types a tab, as before. */
function indentItems(view: EditorView, outward: boolean): boolean {
  const { state } = view;
  if (state.readOnly) return false;
  const lines = selectedItems(state);
  if (!lines) return false;
  const changes: ChangeSpec[] = [];
  for (const line of lines) {
    if (!outward) {
      changes.push({ from: line.from, insert: INDENT });
    } else {
      const lead = /^(\t| {1,4})/.exec(line.text);
      if (lead) changes.push({ from: line.from, to: line.from + lead[1].length });
    }
  }
  // Shift+Tab at the outer level does nothing, but keeps the cursor here.
  if (changes.length === 0) return true;
  const numbers = lines.map((line) => line.number);
  dispatchWithNumbers(view, changes, undefined, (after) => {
    const wanted: { line: number; firstIsOne?: boolean }[] = [];
    for (const n of numbers) {
      // The item at its new level, and the list it left (the next line at
      // the old level, numbered from where it was).
      wanted.push({ line: n, firstIsOne: !outward });
      for (let next = n + 1; next <= after.doc.lines; next += 1) {
        const item = parseItem(after.doc.line(next).text);
        if (item) {
          wanted.push({ line: next });
          break;
        }
      }
      if (n > 1) wanted.push({ line: n - 1 });
    }
    return wanted;
  });
  return true;
}

/** Ctrl+Enter: ticks or unticks a checkbox; makes a list item or a line of
 * text a checkbox. */
function toggleCheckbox(view: EditorView): boolean {
  const { state } = view;
  if (state.readOnly) return false;
  const changes: ChangeSpec[] = [];
  const done = new Set<number>();
  for (const range of state.selection.ranges) {
    const line = state.doc.lineAt(range.head);
    if (done.has(line.number)) continue;
    done.add(line.number);
    const item = parseItem(line.text);
    if (item && item.boxFrom >= 0) {
      changes.push({ from: line.from + item.boxFrom + 1, to: line.from + item.boxFrom + 2, insert: item.checked ? " " : "x" });
    } else if (item) {
      changes.push({ from: line.from + item.textFrom, insert: "[ ] " });
    } else {
      const indent = /^[ \t]*/.exec(line.text)?.[0] ?? "";
      changes.push({ from: line.from + indent.length, insert: "- [ ] " });
    }
  }
  view.dispatch({ changes, userEvent: "input" });
  return true;
}

/** `[] ` or `[ ] ` typed at the start of a line becomes a checkbox, `- [ ] `. */
const checkboxShorthand = EditorView.inputHandler.of((view, from, to, text) => {
  if (text !== " " || from !== to || view.state.readOnly) return false;
  const line = view.state.doc.lineAt(from);
  const match = /^([ \t]*)\[ ?\]$/.exec(line.text.slice(0, from - line.from));
  if (!match) return false;
  const start = line.from + match[1].length;
  view.dispatch({
    changes: { from: start, to: from, insert: "- [ ] " },
    selection: { anchor: start + 6 },
    userEvent: "input.type",
  });
  return true;
});

/** The list helpers, which work with formatting on or off. */
export function listEditing(): Extension {
  return [
    checkboxShorthand,
    Prec.high(
      keymap.of([
        { key: "Enter", run: continueList },
        { key: "Tab", run: (view) => indentItems(view, false), shift: (view) => indentItems(view, true) },
        { key: "Mod-Enter", run: toggleCheckbox },
      ]),
    ),
  ];
}

class BulletWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const bullet = document.createElement("span");
    bullet.className = "md-bullet";
    bullet.textContent = "•";
    return bullet;
  }
}

class CheckboxWidget extends WidgetType {
  constructor(
    readonly checked: boolean,
    readonly at: number,
  ) {
    super();
  }
  eq(other: CheckboxWidget) {
    return other.checked === this.checked && other.at === this.at;
  }
  toDOM(view: EditorView) {
    const box = document.createElement("span");
    box.className = this.checked ? "md-checkbox checked" : "md-checkbox";
    box.setAttribute("role", "checkbox");
    box.setAttribute("aria-checked", String(this.checked));
    box.title = "Ctrl+Enter ticks it";
    box.addEventListener("mousedown", (event) => {
      event.preventDefault();
      if (event.button !== 0 || view.state.readOnly) return;
      // `at` is the `[`; the mark is the character after it.
      view.dispatch({ changes: { from: this.at + 1, to: this.at + 2, insert: this.checked ? " " : "x" }, userEvent: "input" });
    });
    return box;
  }
  ignoreEvent() {
    return false;
  }
}

const bullet = Decoration.replace({ widget: new BulletWidget() });
const mark = Decoration.mark({ class: "md-mark" });
const number = Decoration.mark({ class: "md-number" });
const done = Decoration.mark({ class: "md-done" });
const bold = Decoration.mark({ class: "md-bold" });
const inlineCode = Decoration.mark({ class: "md-code-inline" });
const codeLine = Decoration.line({ class: "md-code" });
const headingLines = [1, 2, 3, 4, 5, 6].map((level) => Decoration.line({ class: `md-h md-h${Math.min(level, 3)}` }));

/** `**bold**` and `` `code` `` inside a line. */
const INLINE = /(`+)([^`]+?)\1|\*\*([^*\s](?:[^*]*[^*\s])?)\*\*/g;

function formattedLine(line: Line, inCode: boolean, ranges: ReturnType<Decoration["range"]>[]) {
  const text = line.text;
  if (FENCE.test(text) || inCode) {
    ranges.push(codeLine.range(line.from));
    return;
  }
  const heading = HEADING.exec(text);
  if (heading) {
    ranges.push(headingLines[heading[1].length - 1].range(line.from));
    ranges.push(mark.range(line.from, line.from + heading[0].length));
  }
  const item = heading ? null : parseItem(text);
  if (item) {
    const markerFrom = line.from + item.markerFrom;
    if (item.boxFrom >= 0) {
      // `- [ ]` is drawn as one box; a numbered checkbox keeps its number.
      const boxFrom = line.from + item.boxFrom;
      const widget = Decoration.replace({ widget: new CheckboxWidget(item.checked, boxFrom) });
      if (item.bullet) {
        ranges.push(widget.range(markerFrom, boxFrom + 3));
      } else {
        ranges.push(number.range(markerFrom, boxFrom));
        ranges.push(widget.range(boxFrom, boxFrom + 3));
      }
      if (item.checked && line.from + item.textFrom < line.to) ranges.push(done.range(line.from + item.textFrom, line.to));
    } else if (item.bullet) {
      ranges.push(bullet.range(markerFrom, markerFrom + 1));
    } else {
      ranges.push(number.range(markerFrom, line.from + item.textFrom));
    }
  }
  for (const match of text.matchAll(INLINE)) {
    const from = line.from + (match.index ?? 0);
    const to = from + match[0].length;
    if (match[1]) {
      ranges.push(inlineCode.range(from, to));
    } else {
      ranges.push(mark.range(from, from + 2));
      ranges.push(bold.range(from + 2, to - 2));
      ranges.push(mark.range(to - 2, to));
    }
  }
}

/** Headings, bullets, numbers, checkboxes, code and bold, drawn over the
 * text. The Markdown marks that stay visible are dimmed. */
function decorate(view: EditorView): DecorationSet {
  const { doc } = view.state;
  const ranges: ReturnType<Decoration["range"]>[] = [];
  const last = doc.lineAt(view.viewport.to).number;
  const first = doc.lineAt(view.viewport.from).number;
  // Code fences can open above the visible part, so they are counted from
  // the top; lines inside a code block are never formatted.
  let inCode = false;
  for (let n = 1; n <= last; n += 1) {
    const line = doc.line(n);
    const fence = FENCE.test(line.text);
    if (n >= first) formattedLine(line, inCode, ranges);
    if (fence) inCode = !inCode;
  }
  return Decoration.set(ranges, true);
}

/** Formatting drawn over the text, for the formatting setting. */
export function markdownFormatting(): Extension {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = decorate(view);
      }
      update(update: ViewUpdate) {
        if (update.docChanged || update.viewportChanged) this.decorations = decorate(update.view);
      }
    },
    { decorations: (plugin) => plugin.decorations },
  );
}
