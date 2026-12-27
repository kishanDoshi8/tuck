// Markdown in notes (docs/SPEC.md, "Notes", Formatting): editing helpers that
// work on the plain text, and optional formatting drawn over it. The text
// stays the file's text; nothing is converted. Only the line kinds below are
// handled, so no Markdown parser is needed.
import { isolateHistory, moveLineDown, moveLineUp } from "@codemirror/commands";
import {
  ChangeSet,
  EditorSelection,
  EditorState,
  Prec,
  type ChangeSpec,
  type Extension,
  type Line,
  type Text,
  type Transaction,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  keymap,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";

/** One indent step outside code blocks: a tab, like the Tab key types. */
const INDENT = "\t";
const TAB_COLUMNS = 4;
/** The indent step in a code block that has no indented line yet. */
const CODE_INDENT = "  ";

/** `- `, `* `, `+ `, `1. `, `1) `, each optionally followed by `[ ] ` or `[x] `. */
const ITEM = /^([ \t]*)(?:([-*+])|(\d{1,9})([.)]))( +|$)(?:(\[[ xX]\])( +|$))?/;
const HEADING = /^(#{1,6}) /;
const QUOTE = /^> ?/;
/** `---`, `***` or `___` alone on a line (spaces between allowed). */
const RULE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
/** A code fence: its indent, the fence (three or more ` or ~), and the rest
 * (the language, on an opening fence). */
const FENCE = /^([ \t]*)(`{3,}|~{3,})(.*)$/;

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
  // `---` and `* * *` are rules, not bullets.
  if (RULE.test(text)) return null;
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

/** The leading spaces and tabs of a line. */
function leading(text: string): string {
  return /^[ \t]*/.exec(text)?.[0] ?? "";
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

// ---------------------------------------------------------------------------
// Code blocks

/** A fenced code block, by line numbers. */
interface Block {
  open: number;
  /** The closing fence's line; null while the block runs to the end. */
  close: number | null;
  lang: string;
}

/**
 * The code blocks in the text. A fence opens a block; a fence of the same
 * kind, at least as long and with nothing after it, closes it. Notes are
 * short, so the whole text is scanned each time.
 */
function codeBlocks(doc: Text): Block[] {
  const blocks: Block[] = [];
  let current: (Block & { fence: string }) | null = null;
  for (let n = 1; n <= doc.lines; n += 1) {
    const text = doc.line(n).text;
    // Cheap test first: most lines have no fence.
    if (!text.includes("```") && !text.includes("~~~")) continue;
    const fence = FENCE.exec(text);
    if (!fence) continue;
    const [, , marks, rest] = fence;
    if (!current) {
      current = { open: n, close: null, lang: rest.trim().split(/\s/)[0] ?? "", fence: marks };
      blocks.push(current);
    } else if (marks[0] === current.fence[0] && marks.length >= current.fence.length && rest.trim() === "") {
      current.close = n;
      current = null;
    }
  }
  return blocks;
}

/** The block whose code (between its fences) includes line `n`. */
function codeAt(blocks: Block[], n: number): Block | null {
  return blocks.find((block) => n > block.open && (block.close === null || n < block.close)) ?? null;
}

/** Whether line `n` is a fence or code, where list and Markdown rules stop. */
function inCode(state: EditorState, n: number): boolean {
  return codeBlocks(state.doc).some((block) => n >= block.open && (block.close === null || n <= block.close));
}

/** The code lines of a block, first and last (last < first: none). */
function codeLines(doc: Text, block: Block): { first: number; last: number } {
  return { first: block.open + 1, last: block.close === null ? doc.lines : block.close - 1 };
}

/** The indent step a code block uses: a tab if a line starts with one, else
 * the smallest indent in spaces, else two spaces. */
function codeIndent(doc: Text, block: Block): string {
  const { first, last } = codeLines(doc, block);
  let smallest = 0;
  for (let n = first; n <= last; n += 1) {
    const lead = leading(doc.line(n).text);
    if (lead.startsWith("\t")) return "\t";
    if (lead.length > 0 && (smallest === 0 || lead.length < smallest)) smallest = lead.length;
  }
  return smallest > 0 ? " ".repeat(Math.min(smallest, 8)) : CODE_INDENT;
}

/** The longest common prefix of two strings. */
function commonPrefix(a: string, b: string): string {
  let n = 0;
  while (n < a.length && n < b.length && a[n] === b[n]) n += 1;
  return a.slice(0, n);
}

/**
 * Pasted lines fitted to where they go in a code block: the indent the lines
 * share is taken off (the first line counts only if it starts with a space
 * or tab, as it does when a whole line was copied), and the indent of the
 * line pasted into is put on lines 2 and after. Blank lines stay empty.
 */
export function reindent(pasted: string, indent: string): string {
  const lines = pasted.split("\n");
  const counted = lines.slice(1).filter((line) => line.trim() !== "");
  if (/^[ \t]/.test(lines[0])) counted.push(lines[0]);
  let shared = counted.length > 0 ? leading(counted[0]) : "";
  for (const line of counted) shared = commonPrefix(shared, leading(line));
  return lines
    .map((line, index) => {
      if (index === 0) return line.startsWith(shared) ? line.slice(shared.length) : line;
      if (line.trim() === "") return "";
      return indent + line.slice(shared.length);
    })
    .join("\n");
}

/**
 * JSON laid out with two-space indents, each line starting with `base`.
 * The source must be valid JSON. Strings and numbers are copied as they are
 * (JSON.stringify would round `0.1000000000000000055` or big IDs), and empty
 * `{}` and `[]` stay on one line.
 */
export function prettyJson(source: string, base: string): string {
  const step = "  ";
  let out = base;
  let depth = 0;
  let i = 0;
  const space = (char: string) => char === " " || char === "\t" || char === "\n" || char === "\r";
  const newline = () => {
    out += `\n${base}${step.repeat(depth)}`;
  };
  while (i < source.length) {
    const char = source[i];
    if (space(char)) {
      i += 1;
    } else if (char === '"') {
      let end = i + 1;
      while (end < source.length && source[end] !== '"') end += source[end] === "\\" ? 2 : 1;
      out += source.slice(i, end + 1);
      i = end + 1;
    } else if (char === "{" || char === "[") {
      const close = char === "{" ? "}" : "]";
      let next = i + 1;
      while (next < source.length && space(source[next])) next += 1;
      if (source[next] === close) {
        out += char + close;
        i = next + 1;
      } else {
        out += char;
        depth += 1;
        newline();
        i += 1;
      }
    } else if (char === "}" || char === "]") {
      depth -= 1;
      newline();
      out += char;
      i += 1;
    } else if (char === ",") {
      out += ",";
      newline();
      i += 1;
    } else if (char === ":") {
      out += ": ";
      i += 1;
    } else {
      let end = i;
      while (end < source.length && !space(source[end]) && !',:{}[]"'.includes(source[end])) end += 1;
      out += source.slice(i, end);
      i = end;
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Numbered lists

/**
 * Numbers for the numbered list that `lineNumber` is in, counting on from its
 * first item, so inserting or moving an item never leaves two 3s. A run of
 * items at one indent goes on across blank lines and deeper lines (sub
 * points) and ends at anything else. `start` sets where the count starts:
 * the first item's number (default), 1 when `lineNumber` is the first item,
 * or the smallest number in the run (after lines were moved around).
 */
function renumber(state: EditorState, lineNumber: number, start: "first" | "one" | "lowest" = "first"): ChangeSpec[] {
  const doc = state.doc;
  const item = parseItem(doc.line(lineNumber).text);
  if (!item || item.bullet) return [];
  const level = columns(item.indent);
  const sameRun = (line: Line): "item" | "skip" | "end" => {
    if (line.text.trim() === "") return "skip";
    const other = parseItem(line.text);
    const otherLevel = columns(other ? other.indent : leading(line.text));
    if (otherLevel > level) return "skip";
    return other && !other.bullet && otherLevel === level ? "item" : "end";
  };
  let first = lineNumber;
  for (let n = lineNumber - 1; n >= 1; n -= 1) {
    const kind = sameRun(doc.line(n));
    if (kind === "end") break;
    if (kind === "item") first = n;
  }
  const run: { line: Line; item: Item }[] = [];
  for (let n = first; n <= doc.lines; n += 1) {
    const line = doc.line(n);
    const kind = sameRun(line);
    if (kind === "end") break;
    if (kind === "item") run.push({ line, item: parseItem(line.text) as Item });
  }
  let expected =
    start === "lowest"
      ? Math.min(...run.map((entry) => entry.item.number))
      : start === "one" && first === lineNumber
        ? 1
        : run[0].item.number;
  const changes: ChangeSpec[] = [];
  for (const { line, item: current } of run) {
    if (current.number !== expected) {
      const from = line.from + current.markerFrom;
      changes.push({ from, to: from + String(current.number).length, insert: String(expected) });
    }
    expected += 1;
  }
  return changes;
}

type Renumbering = { line: number; start?: "first" | "one" | "lowest" }[];

/** The renumbering of the lists at `lines`, as changes to `state`'s text. */
function numbering(state: EditorState, lines: Renumbering): ChangeSet {
  const seen = new Set<string>();
  const changes: ChangeSpec[] = [];
  for (const { line, start } of lines) {
    if (line < 1 || line > state.doc.lines) continue;
    for (const change of renumber(state, line, start)) {
      const key = JSON.stringify(change);
      if (!seen.has(key)) {
        seen.add(key);
        changes.push(change);
      }
    }
  }
  return ChangeSet.of(changes, state.doc.length);
}

/** Dispatches `first`, then renumbers the lists at `lines` (line numbers in
 * the changed text), as one undoable step. */
function dispatchRenumbered(view: EditorView, first: Transaction, lines: (state: EditorState) => Renumbering, userEvent: string) {
  const after = first.state;
  const second = numbering(after, lines(after));
  view.dispatch({
    changes: first.changes.compose(second),
    selection: after.selection.map(second),
    userEvent,
    scrollIntoView: true,
  });
}

/** Applies `changes`, then renumbers the lists at `lines`, as one step. */
function dispatchWithNumbers(
  view: EditorView,
  changes: ChangeSpec,
  selection: EditorSelection | { anchor: number } | undefined,
  lines: (state: EditorState) => Renumbering,
  userEvent = "input",
) {
  dispatchRenumbered(view, view.state.update({ changes, selection }), lines, userEvent);
}

/** Whether line `lineNumber` is inside a code block (its fences included). */
export function inCodeBlock(doc: Text, lineNumber: number): boolean {
  return codeBlocks(doc).some((block) => lineNumber >= block.open && (block.close === null || lineNumber <= block.close));
}

/**
 * Puts the block a slash command starts in place of the typed `/word`
 * (`from`..`to`, the end of the line), as one undoable step. Headings,
 * quotes, code, rules and tables start at the margin; lists keep the line's indent,
 * and a numbered item is numbered on from the list it joins.
 */
export function startBlock(view: EditorView, id: string, from: number, to: number) {
  const { doc } = view.state;
  const line = doc.lineAt(from);
  const margin = (insert: string, cursor = insert.length) =>
    view.dispatch({
      changes: { from: line.from, to, insert },
      selection: { anchor: line.from + cursor },
      userEvent: "input",
      scrollIntoView: true,
    });
  // A block at the very end gets a line after it, so the cursor can leave.
  const tail = to === doc.length ? "\n" : "";
  switch (id) {
    case "h1":
      return margin("# ");
    case "h2":
      return margin("## ");
    case "h3":
      return margin("### ");
    case "quote":
      return margin("> ");
    case "code":
      return margin("```\n\n```" + tail, 4);
    case "rule":
      return margin("---\n");
    case "table":
      // Two columns to fill in, the cursor in the first header cell (on
      // "Column 1", selected, so typing replaces it).
      return view.dispatch({
        changes: { from: line.from, to, insert: "| Column 1 | Column 2 |\n| --- | --- |\n|  |  |" + tail },
        selection: { anchor: line.from + 2, head: line.from + 10 },
        userEvent: "input",
        scrollIntoView: true,
      });
    case "number":
      return dispatchWithNumbers(view, { from, to, insert: "1. " }, { anchor: from + 3 }, (state) => [
        { line: state.doc.lineAt(from).number },
      ]);
    default: {
      const insert = id === "check" ? "- [ ] " : "- ";
      view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + insert.length }, userEvent: "input", scrollIntoView: true });
    }
  }
}

// ---------------------------------------------------------------------------
// Commands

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
  if (!item || range.head - line.from < item.textFrom || inCode(state, line.number)) return false;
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

/**
 * Enter in code keeps the line's indent. Enter at the end of a fence that
 * opens a block with no closing fence adds the closing fence, and a line
 * after it when the block is at the end of the note, so the cursor can
 * always leave the block with the down arrow.
 */
function codeEnter(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  if (state.readOnly || state.selection.ranges.length > 1) return false;
  const line = state.doc.lineAt(range.from);
  const blocks = codeBlocks(state.doc);
  const opening = blocks.find((block) => block.open === line.number);
  if (opening && range.empty && range.head === line.to) {
    const indent = leading(line.text);
    if (opening.close !== null) {
      view.dispatch(state.replaceSelection(`\n${indent}`), { userEvent: "input", scrollIntoView: true });
      return true;
    }
    const fence = (FENCE.exec(line.text) as RegExpExecArray)[2];
    const last = line.number === state.doc.lines;
    const insert = `\n${indent}\n${indent}${fence}${last ? "\n" : ""}`;
    view.dispatch({
      changes: { from: line.to, insert },
      selection: { anchor: line.to + 1 + indent.length },
      userEvent: "input",
      scrollIntoView: true,
    });
    return true;
  }
  if (!codeAt(blocks, line.number)) return false;
  const indent = leading(line.text).slice(0, range.from - line.from);
  view.dispatch(state.replaceSelection(`\n${indent}`), { userEvent: "input", scrollIntoView: true });
  return true;
}

/**
 * Shift+Enter: a new line inside a quote (it starts with `> `) or inside a
 * list item (indented under its text, without a marker). Elsewhere it is a
 * plain line break, and in code it keeps the indent like Enter.
 */
function lineInside(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  if (state.readOnly || state.selection.ranges.length > 1) return false;
  const line = state.doc.lineAt(range.from);
  if (inCode(state, line.number)) return codeEnter(view);
  const quote = QUOTE.exec(line.text);
  const item = quote ? null : parseItem(line.text);
  let prefix: string;
  if (quote && range.from - line.from >= quote[0].length) {
    prefix = "> ";
  } else if (item && range.from - line.from >= item.textFrom) {
    prefix = item.indent + " ".repeat(item.textFrom - item.markerFrom);
  } else {
    return false;
  }
  view.dispatch(state.replaceSelection(`\n${prefix}`), { userEvent: "input", scrollIntoView: true });
  return true;
}

/** Down arrow on the closing fence at the very end: adds a line to move to,
 * so text can be written after the block. */
function leaveCodeAtEnd(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  if (!range.empty || state.readOnly) return false;
  const line = state.doc.lineAt(range.head);
  if (line.number !== state.doc.lines || !codeBlocks(state.doc).some((block) => block.close === line.number)) return false;
  view.dispatch({ changes: { from: line.to, insert: "\n" }, selection: { anchor: line.to + 1 }, userEvent: "input", scrollIntoView: true });
  return true;
}

/**
 * Tab and Shift+Tab. With a selection, or on a list item, Tab indents the
 * lines one step and Shift+Tab takes one step off; a list item becomes a sub
 * point (a numbered one starts at 1) or moves back out. Without a selection
 * Tab types an indent step at the cursor, and Shift+Tab outdents the line.
 * In a code block the step is the block's own (see codeIndent).
 */
function indentLines(view: EditorView, outward: boolean): boolean {
  const { state } = view;
  if (state.readOnly) return false;
  const { doc } = state;
  const range = state.selection.main;
  const blocks = codeBlocks(doc);
  const firstLine = doc.lineAt(range.from);
  let lastLine = doc.lineAt(range.to);
  // A selection ending at the start of a line does not take that line.
  if (!range.empty && range.to === lastLine.from && lastLine.number > firstLine.number) lastLine = doc.line(lastLine.number - 1);
  const block = codeAt(blocks, firstLine.number);
  const code = block && codeAt(blocks, lastLine.number) === block ? block : null;
  const step = code ? codeIndent(doc, code) : INDENT;
  const listLine = (line: Line) => !code && parseItem(line.text) !== null && !inCode(state, line.number);

  if (range.empty && !outward && !listLine(firstLine)) {
    view.dispatch(state.replaceSelection(step), { userEvent: "input.type", scrollIntoView: true });
    return true;
  }

  const lines: Line[] = [];
  for (let n = firstLine.number; n <= lastLine.number; n += 1) lines.push(doc.line(n));
  const changes: ChangeSpec[] = [];
  for (const line of lines) {
    if (!outward) {
      if (line.text.trim() !== "" || lines.length === 1) changes.push({ from: line.from, insert: listLine(line) ? INDENT : step });
    } else {
      const lead = leading(line.text);
      if (lead.startsWith("\t")) {
        changes.push({ from: line.from, to: line.from + 1 });
      } else if (lead.length > 0) {
        const width = Math.min(lead.length, step === "\t" ? TAB_COLUMNS : step.length);
        changes.push({ from: line.from, to: line.from + width });
      }
    }
  }
  // Shift+Tab with nothing to take off does nothing, but keeps the key here.
  if (changes.length === 0) return true;
  const items = lines.filter(listLine).map((line) => line.number);
  dispatchWithNumbers(
    view,
    changes,
    undefined,
    (after) => {
      const wanted: Renumbering = [];
      for (const n of items) {
        // The item at its new level, and the list it left (the next item,
        // numbered from where it was, and the one before).
        wanted.push({ line: n, start: outward ? "first" : "one" });
        for (let next = n + 1; next <= after.doc.lines; next += 1) {
          if (parseItem(after.doc.line(next).text)) {
            wanted.push({ line: next });
            break;
          }
        }
        wanted.push({ line: n - 1 });
      }
      return wanted;
    },
    outward ? "delete.dedent" : "input.indent",
  );
  return true;
}

/** The lines a selection range covers; one ending at the start of a line
 * does not take that line. */
function coveredLines(state: EditorState, from: number, to: number): Line[] {
  const first = state.doc.lineAt(from);
  let last = state.doc.lineAt(to);
  if (to > from && to === last.from && last.number > first.number) last = state.doc.line(last.number - 1);
  const lines: Line[] = [];
  for (let n = first.number; n <= last.number; n += 1) lines.push(state.doc.line(n));
  return lines;
}

/**
 * Ctrl+Enter: on checkboxes, ticks them, or unticks them when all are
 * ticked; other lines (list items or text) become checkboxes. Works on every
 * selected line; blank lines and code are skipped.
 */
function toggleCheckbox(view: EditorView): boolean {
  const { state } = view;
  if (state.readOnly) return false;
  const seen = new Set<number>();
  const lines: { line: Line; item: Item | null }[] = [];
  for (const range of state.selection.ranges) {
    for (const line of coveredLines(state, range.from, range.to)) {
      if (seen.has(line.number)) continue;
      seen.add(line.number);
      // A blank line counts only when it is the whole selection.
      if (line.text.trim() === "" && !(range.empty && state.selection.ranges.length === 1)) continue;
      if (inCode(state, line.number)) continue;
      lines.push({ line, item: parseItem(line.text) });
    }
  }
  if (lines.length === 0) return false;
  const boxes = lines.filter(({ item }) => item && item.boxFrom >= 0);
  const changes: ChangeSpec[] = [];
  if (boxes.length === lines.length) {
    const tick = boxes.some(({ item }) => !item?.checked);
    for (const { line, item } of boxes) {
      if (item && item.checked !== tick) {
        changes.push({ from: line.from + item.boxFrom + 1, to: line.from + item.boxFrom + 2, insert: tick ? "x" : " " });
      }
    }
  } else {
    for (const { line, item } of lines) {
      if (item && item.boxFrom >= 0) continue;
      if (item) changes.push({ from: line.from + item.textFrom, insert: "[ ] " });
      else changes.push({ from: line.from + leading(line.text).length, insert: "- [ ] " });
    }
  }
  if (changes.length > 0) view.dispatch({ changes, userEvent: "input" });
  return true;
}

/** How many `*` run back from `pos` (or forward, with `step` 1), up to 3. */
function stars(state: EditorState, pos: number, step: 1 | -1): number {
  let count = 0;
  while (count < 3) {
    const at = step === 1 ? pos + count : pos - count - 1;
    if (at < 0 || at >= state.doc.length || state.sliceDoc(at, at + 1) !== "*") break;
    count += 1;
  }
  return count;
}

/**
 * Ctrl+B and Ctrl+I: puts `**` or `*` around the selection, or takes them
 * away when they are already there. Without a selection the marks go in
 * with the cursor between them.
 */
function toggleEmphasis(mark: "**" | "*") {
  return (view: EditorView): boolean => {
    const { state } = view;
    if (state.readOnly) return false;
    const size = mark.length;
    view.dispatch(
      state.changeByRange((range) => {
        const before = stars(state, range.from, -1);
        const after = stars(state, range.to, 1);
        // `***x***` is bold and italic; one star either side is italic.
        const has = size === 2 ? before >= 2 && after >= 2 : before % 2 === 1 && after % 2 === 1;
        if (has) {
          return {
            changes: [
              { from: range.from - size, to: range.from },
              { from: range.to, to: range.to + size },
            ],
            range: EditorSelection.range(range.anchor - size, range.head - size),
          };
        }
        return {
          changes: [
            { from: range.from, insert: mark },
            { from: range.to, insert: mark },
          ],
          range: EditorSelection.range(range.anchor + size, range.head + size),
        };
      }),
      { userEvent: "input", scrollIntoView: true },
    );
    return true;
  };
}

/** Ctrl+Shift+X and Ctrl+Shift+H: put `~~` or `==` around each selection
 * (strikethrough, highlight), or take them off when they are there. */
function toggleWrap(mark: "~~" | "==") {
  return (view: EditorView): boolean => {
    const { state } = view;
    if (state.readOnly) return false;
    const size = mark.length;
    view.dispatch(
      state.changeByRange((range) => {
        const has =
          state.sliceDoc(range.from - size, range.from) === mark && state.sliceDoc(range.to, range.to + size) === mark;
        if (has) {
          return {
            changes: [
              { from: range.from - size, to: range.from },
              { from: range.to, to: range.to + size },
            ],
            range: EditorSelection.range(range.anchor - size, range.head - size),
          };
        }
        return {
          changes: [
            { from: range.from, insert: mark },
            { from: range.to, insert: mark },
          ],
          range: EditorSelection.range(range.anchor + size, range.head + size),
        };
      }),
      { userEvent: "input", scrollIntoView: true },
    );
    return true;
  };
}

/** Alt+Up and Alt+Down move the line (or the selected lines); numbered
 * lists the lines leave or join are numbered again, in the same step. */
function moveLines(up: boolean) {
  return (view: EditorView): boolean => {
    if (view.state.readOnly) return false;
    const moved: { tr?: Transaction } = {};
    const command = up ? moveLineUp : moveLineDown;
    if (!command({ state: view.state, dispatch: (tr) => (moved.tr = tr) })) return false;
    if (!moved.tr) return true;
    dispatchRenumbered(
      view,
      moved.tr,
      (after) => {
        const range = after.selection.main;
        const from = after.doc.lineAt(range.from).number;
        const to = after.doc.lineAt(range.to).number;
        const wanted: Renumbering = [];
        for (let n = from - 1; n <= to + 1; n += 1) wanted.push({ line: n, start: "lowest" });
        return wanted;
      },
      "move.line",
    );
    return true;
  };
}

/** Ctrl+Shift+F in a code block: lays out the block's JSON. Text that is
 * not valid JSON is left as it is. */
function formatJson(view: EditorView): boolean {
  const { state } = view;
  if (state.readOnly) return false;
  const block = codeAt(codeBlocks(state.doc), state.doc.lineAt(state.selection.main.head).number);
  if (!block) return false;
  const { first, last } = codeLines(state.doc, block);
  if (last < first) return true;
  const from = state.doc.line(first).from;
  const to = state.doc.line(last).to;
  const source = state.sliceDoc(from, to);
  try {
    JSON.parse(source);
  } catch {
    return true;
  }
  let base: string | null = null;
  for (const line of source.split("\n")) {
    if (line.trim() !== "") base = base === null ? leading(line) : commonPrefix(base, leading(line));
  }
  const pretty = prettyJson(source, base ?? "");
  if (pretty !== source) {
    view.dispatch({ changes: { from, to, insert: pretty }, selection: { anchor: from }, userEvent: "input.format", scrollIntoView: true });
  }
  return true;
}

/** The text of a code block, without its fences. */
function codeText(doc: Text, block: Block): string {
  const { first, last } = codeLines(doc, block);
  return last < first ? "" : doc.sliceString(doc.line(first).from, doc.line(last).to);
}

/** Ctrl+Shift+C in a code block (or on its fences): copies its code. */
function copyCode(onCopy: (text: string) => Promise<void>) {
  return (view: EditorView): boolean => {
    const { doc } = view.state;
    const n = doc.lineAt(view.state.selection.main.head).number;
    const block = codeBlocks(doc).find((each) => n >= each.open && (each.close === null || n <= each.close));
    if (!block) return false;
    onCopy(codeText(doc, block)).catch(() => {});
    return true;
  };
}

/** An opening fence partly deleted (one or two fence characters, maybe the
 * language): while it is retyped, its closing fence waits. */
const PARTIAL_FENCE = /^[ \t]*(`{1,2}|~{1,2})[^`~\s]*[ \t]*$/;

/**
 * When an edit takes the fence off a block's opening line, the closing fence
 * goes too, in the same step: left alone, it would open a new block that
 * runs over the rest of the note. One or two fence characters left at the
 * start of the line mean the fence is being retyped, so the closing fence
 * waits; once that line is cleared too, the bare fence below it (by then
 * read as an opening fence) goes. Undo and redo are left as they are.
 */
const closingFenceFollows = EditorState.transactionFilter.of((tr) => {
  if (!tr.docChanged || !(tr.isUserEvent("input") || tr.isUserEvent("delete"))) return tr;
  const before = tr.startState.doc;
  const after = tr.newDoc;
  const blocks = codeBlocks(before);
  const removals: ChangeSpec[] = [];
  const removed = new Set<number>();
  /** Removes old line `n` (a fence the edit did not touch). */
  const remove = (n: number) => {
    if (removed.has(n)) return;
    removed.add(n);
    const line = before.line(n);
    const from = tr.changes.mapPos(line.from, 1);
    const to = tr.changes.mapPos(line.to, -1);
    removals.push(from > 0 ? { from: from - 1, to } : { from, to: Math.min(to + 1, after.length) });
  };
  for (const block of blocks) {
    if (block.close === null) continue;
    const open = before.line(block.open);
    const close = before.line(block.close);
    if (!tr.changes.touchesRange(open.from, open.to) || tr.changes.touchesRange(close.from, close.to)) continue;
    const now = after.lineAt(tr.changes.mapPos(open.from, -1));
    // The opening line deleted with its code, leaving the closing fence.
    const swallowed = now.from === tr.changes.mapPos(close.from, 1);
    if (!swallowed && (FENCE.test(now.text) || /^[ \t]*(`{1,2}|~{1,2})(?![`~])/.test(now.text))) continue;
    remove(block.close);
  }
  // A partly deleted opening fence cleared: the closing fence it left.
  tr.changes.iterChangedRanges((fromA, toA) => {
    for (let n = before.lineAt(fromA).number; n <= before.lineAt(toA).number; n += 1) {
      const line = before.line(n);
      const partial = PARTIAL_FENCE.exec(line.text);
      if (!partial || codeAt(blocks, n)) continue;
      const left = after.sliceString(tr.changes.mapPos(line.from, -1), tr.changes.mapPos(line.to, 1));
      if (left.trim() !== "") continue;
      const next = blocks.find((block) => block.open > n);
      if (!next) continue;
      const fence = FENCE.exec(before.line(next.open).text) as RegExpExecArray;
      const bare = fence[2][0] === partial[1][0] && fence[3].trim() === "";
      const target = before.line(next.open);
      if (bare && !tr.changes.touchesRange(target.from, target.to)) remove(next.open);
    }
  });
  if (removals.length === 0) return tr;
  return [tr, { changes: removals, sequential: true }];
});

/** `[] ` or `[ ] ` typed at the start of a line becomes a checkbox, `- [ ] `. */
const checkboxShorthand = EditorView.inputHandler.of((view, from, to, text) => {
  if (text !== " " || from !== to || view.state.readOnly) return false;
  const line = view.state.doc.lineAt(from);
  const match = /^([ \t]*)\[ ?\]$/.exec(line.text.slice(0, from - line.from));
  if (!match || inCode(view.state, line.number)) return false;
  const start = line.from + match[1].length;
  view.dispatch({
    changes: { from: start, to: from, insert: "- [ ] " },
    selection: { anchor: start + 6 },
    userEvent: "input.type",
  });
  return true;
});

/**
 * Text pasted into a code block is fitted to the block (see reindent). The
 * paste goes in first as it was and the fitting is its own step, so Ctrl+Z
 * brings back the text exactly as it was copied.
 */
const codePaste = EditorView.domEventHandlers({
  paste: (event, view) => {
    const pasted = event.clipboardData?.getData("text/plain").replace(/\r\n?/g, "\n") ?? "";
    const { state } = view;
    const range = state.selection.main;
    if (!pasted.includes("\n") || state.readOnly || state.selection.ranges.length > 1) return false;
    const line = state.doc.lineAt(range.from);
    if (!codeAt(codeBlocks(state.doc), line.number)) return false;
    const fitted = reindent(pasted, leading(line.text).slice(0, range.from - line.from));
    event.preventDefault();
    view.dispatch({
      changes: { from: range.from, to: range.to, insert: pasted },
      selection: { anchor: range.from + pasted.length },
      userEvent: "input.paste",
      scrollIntoView: true,
    });
    if (fitted !== pasted) {
      view.dispatch({
        changes: { from: range.from, to: range.from + pasted.length, insert: fitted },
        selection: { anchor: range.from + fitted.length },
        annotations: isolateHistory.of("full"),
        userEvent: "input.paste.indent",
        scrollIntoView: true,
      });
    }
    return true;
  },
});

/** The editing helpers, which work with formatting on or off. `onCopy`
 * copies a code block's text (Ctrl+Shift+C). */
export function markdownEditing(onCopy: (text: string) => Promise<void>): Extension {
  return [
    checkboxShorthand,
    closingFenceFollows,
    Prec.high(codePaste),
    Prec.high(
      keymap.of([
        { key: "Enter", run: (view) => codeEnter(view) || continueList(view), shift: lineInside },
        { key: "Tab", run: (view) => indentLines(view, false), shift: (view) => indentLines(view, true) },
        { key: "Mod-Enter", run: toggleCheckbox },
        { key: "Mod-b", run: toggleEmphasis("**") },
        { key: "Mod-i", run: toggleEmphasis("*") },
        { key: "Mod-Shift-x", run: toggleWrap("~~") },
        { key: "Mod-Shift-h", run: toggleWrap("==") },
        { key: "Alt-ArrowUp", run: moveLines(true) },
        { key: "Alt-ArrowDown", run: moveLines(false) },
        { key: "Mod-Shift-f", run: formatJson },
        { key: "Mod-Shift-c", run: copyCode(onCopy) },
        { key: "ArrowDown", run: leaveCodeAtEnd },
      ]),
    ),
  ];
}

// ---------------------------------------------------------------------------
// Formatting

/** The Markdown mark at the start of a line that formatting hides, and
 * where the line's own text starts. */
function lineMark(text: string): { textFrom: number; item: Item | null } | null {
  const heading = HEADING.exec(text);
  if (heading) return { textFrom: heading[0].length, item: null };
  const quote = QUOTE.exec(text);
  if (quote) return { textFrom: quote[0].length, item: null };
  const item = parseItem(text);
  return item ? { textFrom: item.textFrom, item } : null;
}

/**
 * Backspace at the start of a heading, quote or list item's text takes the
 * hidden mark away, so the line becomes plain text (keeping its indent). At
 * the start of a code block's first line it takes the block's fences away.
 */
function removeLineMark(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  if (!range.empty || state.readOnly || state.selection.ranges.length > 1) return false;
  const line = state.doc.lineAt(range.head);
  if (range.head === line.from) {
    const block = codeBlocks(state.doc).find((each) => each.open === line.number - 1 && each.close !== line.number);
    if (block) {
      // At the start of a block's first line: the fences go, the code stays.
      const open = state.doc.line(block.open);
      const changes: ChangeSpec[] = [{ from: open.from, to: open.to + 1 }];
      if (block.close !== null) {
        const close = state.doc.line(block.close);
        changes.push({ from: close.from - 1, to: close.to });
      }
      view.dispatch({ changes, selection: { anchor: open.from }, userEvent: "delete.backward", scrollIntoView: true });
      return true;
    }
  }
  const mark = lineMark(line.text);
  if (!mark || range.head - line.from !== mark.textFrom || inCode(state, line.number)) return false;
  const from = line.from + (mark.item ? mark.item.markerFrom : 0);
  dispatchWithNumbers(
    view,
    { from, to: line.from + mark.textFrom },
    { anchor: from },
    () => [{ line: line.number + 1 }],
    "delete.backward",
  );
  return true;
}

/**
 * With the marks hidden, a cursor before a line's text (from a click, Home
 * or the arrows) would type into the hidden mark, so it is moved to the
 * start of the text. Selections are left alone.
 */
const keepCursorOutOfMarks = EditorState.transactionFilter.of((tr) => {
  if (!tr.selection && !tr.docChanged) return tr;
  const state = tr.state;
  const selection = state.selection;
  let moved = false;
  const ranges = selection.ranges.map((range) => {
    if (!range.empty) return range;
    const line = state.doc.lineAt(range.head);
    const mark = lineMark(line.text);
    if (!mark || range.head - line.from >= mark.textFrom || inCode(state, line.number)) return range;
    moved = true;
    return EditorSelection.cursor(line.from + mark.textFrom);
  });
  if (!moved) return tr;
  return [tr, { selection: EditorSelection.create(ranges, selection.mainIndex), sequential: true }];
});

/** a, b, … z, aa, ab: the second level of a numbered list. */
function letters(n: number): string {
  let label = "";
  for (let rest = n; rest > 0; rest = Math.floor((rest - 1) / 26)) label = String.fromCharCode(97 + ((rest - 1) % 26)) + label;
  return label || String(n);
}

/** i, ii, iii, iv: the third level of a numbered list. */
function roman(n: number): string {
  if (n <= 0 || n >= 4000) return String(n);
  const values: [number, string][] = [
    [1000, "m"], [900, "cm"], [500, "d"], [400, "cd"], [100, "c"], [90, "xc"],
    [50, "l"], [40, "xl"], [10, "x"], [9, "ix"], [5, "v"], [4, "iv"], [1, "i"],
  ];
  let label = "";
  let rest = n;
  for (const [value, symbol] of values) {
    while (rest >= value) {
      label += symbol;
      rest -= value;
    }
  }
  return label;
}

/** The number shown for a numbered item `depth` levels deep: 1, a, i, then
 * 1 again. The file keeps its digits. */
export function numberLabel(number: number, depth: number): string {
  const level = depth % 3;
  return level === 1 ? letters(number) : level === 2 ? roman(number) : String(number);
}

class BulletWidget extends WidgetType {
  constructor(readonly depth: number) {
    super();
  }
  eq(other: BulletWidget) {
    return other.depth === this.depth;
  }
  toDOM() {
    const bullet = document.createElement("span");
    // Drawn in CSS: a dot, a ring, then a square, the same in every font.
    bullet.className = `md-bullet md-bullet-${this.depth % 3}`;
    bullet.setAttribute("aria-hidden", "true");
    return bullet;
  }
}

class NumberWidget extends WidgetType {
  constructor(readonly label: string) {
    super();
  }
  eq(other: NumberWidget) {
    return other.label === this.label;
  }
  toDOM() {
    const number = document.createElement("span");
    number.className = "md-number";
    number.textContent = this.label;
    return number;
  }
}

const SVG = "http://www.w3.org/2000/svg";

/** A small inline SVG. Drawn as an element rather than a CSS mask, which
 * older WebView2 versions show as a solid square. */
function icon(className: string, viewBox: string, shapes: [string, Record<string, string>][]): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("class", className);
  svg.setAttribute("viewBox", viewBox);
  svg.setAttribute("aria-hidden", "true");
  for (const [tag, attributes] of shapes) {
    const shape = document.createElementNS(SVG, tag);
    for (const [name, value] of Object.entries(attributes)) shape.setAttribute(name, value);
    svg.append(shape);
  }
  return svg;
}

/**
 * A checkbox. Ticking it keeps the same element (updateDOM), so the tick
 * draws in with a CSS transition, while a box scrolled into view appears
 * as it is, without replaying it.
 */
class CheckboxWidget extends WidgetType {
  constructor(readonly checked: boolean) {
    super();
  }
  eq(other: CheckboxWidget) {
    return other.checked === this.checked;
  }
  private show(box: HTMLElement) {
    box.classList.toggle("checked", this.checked);
    box.setAttribute("aria-checked", String(this.checked));
  }
  toDOM(view: EditorView) {
    const box = document.createElement("span");
    box.className = "md-checkbox";
    box.setAttribute("role", "checkbox");
    box.title = "Ctrl+Enter ticks it";
    box.append(icon("md-tick", "0 0 16 16", [["path", { d: "M4 8.4l2.6 2.6L12 5.4", pathLength: "1" }]]));
    this.show(box);
    box.addEventListener("mousedown", (event) => {
      event.preventDefault();
      if (event.button !== 0 || view.state.readOnly) return;
      // The element outlives edits above it, so the box is found from where
      // it is now: its line's `[ ]`.
      const line = view.state.doc.lineAt(view.posAtDOM(box));
      const item = parseItem(line.text);
      if (!item || item.boxFrom < 0) return;
      const mark = line.from + item.boxFrom + 1;
      view.dispatch({ changes: { from: mark, to: mark + 1, insert: item.checked ? " " : "x" }, userEvent: "input" });
    });
    return box;
  }
  updateDOM(dom: HTMLElement) {
    this.show(dom);
    return true;
  }
  ignoreEvent() {
    return false;
  }
}

/** The bar an opening fence is drawn as: the language and a copy button. */
class FenceWidget extends WidgetType {
  constructor(
    readonly lang: string,
    readonly onCopy: (text: string) => Promise<void>,
  ) {
    super();
  }
  eq(other: FenceWidget) {
    return other.lang === this.lang;
  }
  toDOM(view: EditorView) {
    const bar = document.createElement("span");
    bar.className = "md-fence-bar";
    const lang = document.createElement("span");
    lang.className = "md-fence-lang";
    lang.textContent = this.lang;
    const copy = document.createElement("button");
    copy.type = "button";
    copy.className = "md-fence-copy";
    const label = document.createElement("span");
    label.textContent = "Copy";
    copy.append(
      icon("md-copy-icon", "0 0 16 16", [
        ["rect", { x: "5.5", y: "5.5", width: "8", height: "8", rx: "1.5" }],
        ["path", { d: "M10.5 3.5v-.5a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h.5" }],
      ]),
      label,
    );
    copy.title = "Copy the code (kept out of clipboard history)";
    copy.addEventListener("mousedown", (event) => event.preventDefault());
    copy.addEventListener("click", () => {
      const { doc } = view.state;
      const open = doc.lineAt(view.posAtDOM(bar)).number;
      const block = codeBlocks(doc).find((each) => each.open === open);
      if (!block) return;
      this.onCopy(codeText(doc, block)).then(
        () => {
          label.textContent = "Copied";
          copy.classList.add("done");
          window.setTimeout(() => {
            label.textContent = "Copy";
            copy.classList.remove("done");
          }, 1500);
        },
        () => {},
      );
    });
    bar.append(lang, copy);
    return bar;
  }
  /** Clicks on the button stay with it; a click elsewhere on the bar puts
   * the cursor on the fence, which shows it as text. */
  ignoreEvent(event: Event) {
    return event.target instanceof Element && event.target.closest(".md-fence-copy") !== null;
  }
}

/** Grey text on an empty heading or quote, whose hidden mark would
 * otherwise leave nothing to show what the line is. */
class HintWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  eq(other: HintWidget) {
    return other.text === this.text;
  }
  toDOM() {
    const hint = document.createElement("span");
    hint.className = "md-hint";
    hint.setAttribute("aria-hidden", "true");
    hint.textContent = this.text;
    return hint;
  }
}

/** "2/4" after a heading: the checkboxes ticked in its section. */
class ProgressWidget extends WidgetType {
  constructor(
    readonly done: number,
    readonly total: number,
  ) {
    super();
  }
  eq(other: ProgressWidget) {
    return other.done === this.done && other.total === this.total;
  }
  toDOM() {
    const badge = document.createElement("span");
    badge.className = this.done === this.total ? "md-progress complete" : "md-progress";
    // A ring that fills clockwise from the top: the arc's length is the
    // share ticked (pathLength 1 makes the dash a fraction).
    const share = String(this.done / this.total);
    badge.append(
      icon("md-ring", "0 0 12 12", [
        ["circle", { cx: "6", cy: "6", r: "4.5", class: "md-ring-track" }],
        ["circle", { cx: "6", cy: "6", r: "4.5", class: "md-ring-fill", pathLength: "1", "stroke-dasharray": `${share} 1` }],
      ]),
      `${this.done}/${this.total}`,
    );
    badge.title = `${this.done} of ${this.total} ticked in this section`;
    badge.setAttribute("aria-hidden", "true");
    return badge;
  }
}

/** Checkboxes counted for one heading. */
interface Tally {
  done: number;
  total: number;
}

/**
 * The checkboxes of the checklist right under each heading, by the
 * heading's line number. The list must start on the next line, with no
 * blank line between, and runs to a blank line, a heading, a code fence or
 * text at the margin; indented sub items and continuation lines are part of
 * it. Only that list counts, so a heading never reports boxes further down
 * its section, and a parent heading never reports its sub headings' lists.
 */
export function headingTallies(doc: Text): Map<number, Tally> {
  const tallies = new Map<number, Tally>();
  // A `# ` inside a code block is code, not a heading.
  const code = new Set<number>();
  for (const block of codeBlocks(doc)) {
    for (let n = block.open; n <= (block.close ?? doc.lines); n += 1) code.add(n);
  }
  for (let n = 1; n < doc.lines; n += 1) {
    if (code.has(n) || !HEADING.test(doc.line(n).text)) continue;
    const tally = { done: 0, total: 0 };
    for (let m = n + 1; m <= doc.lines; m += 1) {
      const text = doc.line(m).text;
      const item = parseItem(text);
      if (m === n + 1 && !item) break;
      // Blank lines, headings, fences and text at the margin end the list.
      if (!item && (text.trim() === "" || leading(text) === "" || FENCE.test(text.trim()))) break;
      if (item && item.boxFrom >= 0) {
        tally.total += 1;
        if (item.checked) tally.done += 1;
      }
    }
    if (tally.total > 0) tallies.set(n, tally);
  }
  return tallies;
}

const hidden = Decoration.replace({});
const mark = Decoration.mark({ class: "md-mark" });
const done = Decoration.mark({ class: "md-done" });
const bold = Decoration.mark({ class: "md-bold" });
const italic = Decoration.mark({ class: "md-italic" });
const strike = Decoration.mark({ class: "md-strike" });
const highlight = Decoration.mark({ class: "md-highlight" });
const inlineCode = Decoration.mark({ class: "md-code-inline" });
const quoteLine = Decoration.line({ class: "md-quote" });
const ruleLine = Decoration.line({ class: "md-rule" });
const headingLines = [1, 2, 3, 4, 5, 6].map((level) => Decoration.line({ class: `md-h md-h${Math.min(level, 3)}` }));

/** `` `code` ``, `**bold**`, `*italic*`, `~~struck~~` and `==highlighted==`
 * inside a line. `~~` and `==` count only at word edges, so `x==1 && y==2`
 * in a note about code is not highlighted. */
const INLINE =
  /(`+)([^`]+?)\1|\*\*([^*\s](?:[^*]*[^*\s])?)\*\*|\*([^*\s](?:[^*]*[^*\s])?)\*|(?<![\w~])~~([^~\s](?:[^~]*[^~\s])?)~~(?![\w~])|(?<![\w=])==([^=\s](?:[^=]*[^=\s])?)==(?![\w=])/g;

type Range = ReturnType<Decoration["range"]>;

/** What one pass over the text collects. */
interface Pass {
  ranges: Range[];
  /** The hidden line marks, which the cursor steps over as one. */
  atomic: Range[];
  /** Whether the selection touches `from`..`to` (ends included). */
  touched: (from: number, to: number) => boolean;
  /** The checklist under each heading (headingTallies). */
  tallies: Map<number, Tally>;
  doc: Text;
}

function inlineMarks(text: string, offset: number, pass: Pass) {
  for (const match of text.matchAll(INLINE)) {
    const from = offset + (match.index ?? 0);
    const to = from + match[0].length;
    const size = match[1] ? match[1].length : match[4] ? 1 : 2;
    const style = match[1] ? inlineCode : match[3] ? bold : match[4] ? italic : match[5] ? strike : highlight;
    // The marks show (dimmed) while the cursor is in or next to the span.
    const marks = pass.touched(from, to) ? mark : hidden;
    pass.ranges.push(marks.range(from, from + size));
    pass.ranges.push(style.range(from + size, to - size));
    pass.ranges.push(marks.range(to - size, to));
  }
}

function formattedLine(line: Line, depth: number, pass: Pass) {
  const { text, from } = line;
  const { ranges, atomic } = pass;
  const replace = (start: number, end: number, deco: Decoration) => {
    const range = deco.range(from + start, from + end);
    ranges.push(range);
    atomic.push(range);
  };
  const hint = (label: string) => ranges.push(Decoration.widget({ widget: new HintWidget(label), side: 1 }).range(line.to));
  if (RULE.test(text)) {
    ranges.push(ruleLine.range(from));
    if (!pass.touched(from, line.to)) ranges.push(hidden.range(from, line.to));
    return;
  }
  const heading = HEADING.exec(text);
  const quote = heading ? null : QUOTE.exec(text);
  const item = heading || quote ? null : parseItem(text);
  let textFrom = 0;
  if (heading) {
    ranges.push(headingLines[heading[1].length - 1].range(from));
    replace(0, heading[0].length, hidden);
    textFrom = heading[0].length;
    if (text.length === textFrom) hint(`Heading ${Math.min(heading[1].length, 6)}`);
    const tally = pass.tallies.get(line.number);
    if (tally && tally.total > 0) {
      ranges.push(Decoration.widget({ widget: new ProgressWidget(tally.done, tally.total), side: 2 }).range(line.to));
    }
  } else if (quote) {
    // The first and last lines of a quote get the rounded corners.
    const isQuote = (n: number) => n >= 1 && n <= pass.doc.lines && QUOTE.test(pass.doc.line(n).text);
    const ends = [isQuote(line.number - 1) ? "" : "md-quote-first", isQuote(line.number + 1) ? "" : "md-quote-last"];
    ranges.push(quoteLine.range(from));
    if (ends.some(Boolean)) ranges.push(Decoration.line({ class: ends.join(" ").trim() }).range(from));
    replace(0, quote[0].length, hidden);
    textFrom = quote[0].length;
    if (text.trim() === ">") hint("Quote");
  } else if (item) {
    const checkbox = (start: number) =>
      Decoration.replace({ widget: new CheckboxWidget(item.checked) }).range(from + start, from + item.textFrom);
    if (item.bullet) {
      if (item.boxFrom >= 0) {
        const range = checkbox(item.markerFrom);
        ranges.push(range);
        atomic.push(range);
      } else {
        replace(item.markerFrom, item.textFrom, Decoration.replace({ widget: new BulletWidget(depth) }));
      }
    } else {
      const label = `${numberLabel(item.number, depth)}${item.delimiter}`;
      const end = item.boxFrom >= 0 ? item.boxFrom : item.textFrom;
      replace(item.markerFrom, end, Decoration.replace({ widget: new NumberWidget(label) }));
      if (item.boxFrom >= 0) {
        const range = checkbox(item.boxFrom);
        ranges.push(range);
        atomic.push(range);
      }
    }
    if (item.checked && item.textFrom < text.length) ranges.push(done.range(from + item.textFrom, line.to));
    textFrom = item.textFrom;
  }
  inlineMarks(text.slice(textFrom), from + textFrom, pass);
}

/** The code block lines: a card, with the opening fence drawn as a bar and
 * the closing one hidden while the cursor is elsewhere. */
function codeLine(line: Line, block: Block, last: number, onCopy: (text: string) => Promise<void>, pass: Pass) {
  const classes = ["md-code"];
  const active = pass.touched(line.from, line.to);
  if (line.number === block.open) {
    classes.push("md-code-open");
    if (!active) pass.ranges.push(Decoration.replace({ widget: new FenceWidget((FENCE.exec(line.text) as RegExpExecArray)[3].trim().split(/\s/)[0] ?? "", onCopy) }).range(line.from, line.to));
    else pass.ranges.push(mark.range(line.from, line.to));
  } else if (line.number === block.close) {
    classes.push("md-code-close");
    if (!active) {
      classes.push("md-code-slim");
      pass.ranges.push(hidden.range(line.from, line.to));
    } else {
      pass.ranges.push(mark.range(line.from, line.to));
    }
  } else if (line.number === last) {
    // A block with no closing fence yet ends at the end of the note.
    classes.push("md-code-end");
  }
  pass.ranges.push(Decoration.line({ class: classes.join(" ") }).range(line.from));
}

/** Headings, lists, checkboxes, quotes, rules, code and inline styles,
 * drawn over the text with the Markdown marks hidden. */
function decorate(view: EditorView, onCopy: (text: string) => Promise<void>): { decorations: DecorationSet; atomic: DecorationSet } {
  const { state } = view;
  const { doc } = state;
  const ranges: Range[] = [];
  const atomic: Range[] = [];
  const selection = state.selection.ranges;
  const pass: Pass = {
    ranges,
    atomic,
    touched: (from, to) => selection.some((range) => range.from <= to && range.to >= from),
    tallies: headingTallies(doc),
    doc,
  };
  const first = doc.lineAt(view.viewport.from).number;
  const last = doc.lineAt(view.viewport.to).number;
  const blocks = codeBlocks(doc);
  // List levels and code blocks start above the visible part, so lines are
  // read from the top. `levels` holds the indent of each open list level.
  const levels: number[] = [];
  let next = 0;
  for (let n = 1; n <= last; n += 1) {
    const line = doc.line(n);
    while (next < blocks.length && blocks[next].close !== null && (blocks[next].close as number) < n) next += 1;
    const block = blocks[next] && n >= blocks[next].open && (blocks[next].close === null || n <= (blocks[next].close as number)) ? blocks[next] : null;
    if (block) {
      if (n >= first) codeLine(line, block, doc.lines, onCopy, pass);
      continue;
    }
    let depth = 0;
    if (line.text.trim() !== "") {
      const item = parseItem(line.text);
      const indent = columns(item ? item.indent : leading(line.text));
      if (item) {
        while (levels.length > 0 && levels[levels.length - 1] > indent) levels.pop();
        if (levels.length === 0 || levels[levels.length - 1] < indent) levels.push(indent);
        depth = levels.length - 1;
      } else if (indent === 0) {
        // Text at the margin ends the list; indented text continues an item.
        levels.length = 0;
      }
    }
    if (n >= first) formattedLine(line, depth, pass);
  }
  return { decorations: Decoration.set(ranges, true), atomic: Decoration.set(atomic, true) };
}

/** Formatting drawn over the text, for the formatting setting. `onCopy`
 * copies a code block's text (the copy button on its bar). */
export function markdownFormatting(onCopy: (text: string) => Promise<void>): Extension {
  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      atomic: DecorationSet;
      constructor(view: EditorView) {
        ({ decorations: this.decorations, atomic: this.atomic } = decorate(view, onCopy));
      }
      update(update: ViewUpdate) {
        if (update.docChanged || update.viewportChanged || update.selectionSet) {
          ({ decorations: this.decorations, atomic: this.atomic } = decorate(update.view, onCopy));
        }
      }
    },
    { decorations: (value) => value.decorations },
  );
  return [
    plugin,
    EditorView.atomicRanges.of((view) => view.plugin(plugin)?.atomic ?? Decoration.none),
    keepCursorOutOfMarks,
    Prec.high(keymap.of([{ key: "Backspace", run: removeLineMark }])),
  ];
}
