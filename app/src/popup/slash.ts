// The slash menu in notes (docs/SPEC.md, "Notes", Slash menu): `/` at the
// start of a line lists the Markdown blocks a note can have, and picking
// one writes its marks. The note stays plain Markdown; the menu only saves
// remembering the marks.
import type { EditorState } from "@codemirror/state";
import { inCodeBlock } from "./markdown";

/** A block the menu can start. */
export interface SlashCommand {
  id: string;
  label: string;
  /** The Markdown it writes, shown next to the label. */
  hint: string;
  /** More words that find it (`todo` finds Checklist). */
  words: string[];
}

/** The menu, in the order shown with nothing typed after the `/`. */
export const SLASH_COMMANDS: SlashCommand[] = [
  { id: "h1", label: "Heading 1", hint: "#", words: ["title", "h1"] },
  { id: "h2", label: "Heading 2", hint: "##", words: ["subtitle", "h2"] },
  { id: "h3", label: "Heading 3", hint: "###", words: ["h3"] },
  { id: "check", label: "Checklist", hint: "- [ ]", words: ["todo", "task", "checkbox"] },
  { id: "bullet", label: "Bulleted list", hint: "-", words: ["ul", "unordered", "points"] },
  { id: "number", label: "Numbered list", hint: "1.", words: ["ol", "ordered", "steps"] },
  { id: "quote", label: "Quote", hint: ">", words: ["blockquote", "callout"] },
  { id: "code", label: "Code block", hint: "```", words: ["snippet", "pre", "fence"] },
  { id: "table", label: "Table", hint: "| |", words: ["grid", "columns", "rows"] },
  { id: "rule", label: "Divider", hint: "---", words: ["rule", "line", "separator", "hr"] },
];

/** A `/` being typed at the start of a line, which the menu completes. */
export interface SlashTrigger {
  /** Where the `/` is and where the typed word ends; a pick replaces it. */
  from: number;
  to: number;
  /** What was typed after the `/`. */
  query: string;
}

/**
 * The slash at the cursor, if any: `/` and letters, alone on the line
 * after its indent, with nothing after the cursor, outside code blocks. A
 * path typed at the start of a line (`/usr/bin`) matches nothing, so the
 * menu goes away and the text stays as typed.
 */
export function slashTrigger(state: EditorState): SlashTrigger | null {
  const range = state.selection.main;
  if (!range.empty || state.readOnly) return null;
  const line = state.doc.lineAt(range.head);
  if (range.head !== line.to) return null;
  const typed = /^[ \t]*\/([A-Za-z0-9]*)$/.exec(line.text);
  if (!typed || inCodeBlock(state.doc, line.number)) return null;
  return { from: line.to - typed[1].length - 1, to: line.to, query: typed[1] };
}

/** The commands matching `query`: label words first, then other words. */
export function slashMatches(query: string): SlashCommand[] {
  const q = query.toLowerCase();
  if (!q) return SLASH_COMMANDS;
  const label = (c: SlashCommand) => c.label.toLowerCase().split(" ").some((word) => word.startsWith(q));
  const other = (c: SlashCommand) => c.words.some((word) => word.startsWith(q));
  return [...SLASH_COMMANDS.filter(label), ...SLASH_COMMANDS.filter((c) => !label(c) && other(c))];
}
