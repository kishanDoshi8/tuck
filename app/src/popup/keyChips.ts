// Vault keys in notes (docs/SPEC.md, "Notes", Key chips): `[[stripe.test.secret_key]]`
// in the file shows as a chip that the cursor treats as one character, and
// clicking it copies the value. The file keeps the plain text, so the note
// reads the same in any other editor.
import { EditorSelection, Prec, type EditorState, type Extension } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  keymap,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";

const KEY = "[A-Za-z0-9_-]+(?:\\.[A-Za-z0-9_-]+)*";

/**
 * A chip in the text: `[[key]]`, or the pointer tuck wrote before chips
 * existed, `→ vault: key`, which shows the same way.
 */
const CHIP = new RegExp(`\\[\\[(${KEY})\\]\\]|→ vault: (${KEY})`, "g");

/** The text a chip is written as. */
export const chipText = (key: string) => `[[${key}]]`;

interface Chip {
  from: number;
  to: number;
  key: string;
}

/** The chips on the lines between `from` and `to`. */
function chipsIn(state: EditorState, from: number, to: number): Chip[] {
  const chips: Chip[] = [];
  let line = state.doc.lineAt(from);
  for (;;) {
    for (const match of line.text.matchAll(CHIP)) {
      const start = line.from + (match.index ?? 0);
      chips.push({ from: start, to: start + match[0].length, key: match[1] ?? match[2] });
    }
    if (line.to >= to || line.number === state.doc.lines) return chips;
    line = state.doc.line(line.number + 1);
  }
}

class ChipWidget extends WidgetType {
  constructor(
    readonly key: string,
    readonly selected: boolean,
    readonly onOpen: (key: string) => void,
  ) {
    super();
  }

  eq(other: ChipWidget) {
    return other.key === this.key && other.selected === this.selected;
  }

  toDOM() {
    const chip = document.createElement("span");
    chip.className = this.selected ? "key-chip selected" : "key-chip";
    chip.textContent = this.key;
    chip.title = "Click to copy the value";
    chip.setAttribute("role", "button");
    chip.addEventListener("mousedown", (event) => {
      // Keep the cursor where it is; the click only copies.
      event.preventDefault();
      if (event.button === 0) this.onOpen(this.key);
    });
    return chip;
  }
}

/** Whether the main selection covers exactly this chip (after a Backspace). */
function isSelected(state: EditorState, chip: Chip): boolean {
  const range = state.selection.main;
  return range.from === chip.from && range.to === chip.to;
}

/**
 * The chips, as an editor extension. `onOpen` runs when a chip is clicked.
 * Backspace next to a chip selects it first, so it is not removed by a
 * keystroke meant for the letter before; the next Backspace removes it.
 * Delete works the same the other way.
 */
export function keyChips(onOpen: (key: string) => void): Extension {
  const build = (view: EditorView): DecorationSet => {
    const ranges = [];
    for (const visible of view.visibleRanges) {
      for (const chip of chipsIn(view.state, visible.from, visible.to)) {
        const widget = new ChipWidget(chip.key, isSelected(view.state, chip), onOpen);
        ranges.push(Decoration.replace({ widget }).range(chip.from, chip.to));
      }
    }
    return Decoration.set(ranges, true);
  };

  const chips = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = build(view);
      }
      update(update: ViewUpdate) {
        if (update.docChanged || update.selectionSet || update.viewportChanged) {
          this.decorations = build(update.view);
        }
      }
    },
    {
      decorations: (plugin) => plugin.decorations,
      provide: (plugin) =>
        EditorView.atomicRanges.of((view) => view.plugin(plugin)?.decorations ?? Decoration.none),
    },
  );

  const selectChip = (view: EditorView, backward: boolean): boolean => {
    const range = view.state.selection.main;
    if (!range.empty || view.state.readOnly) return false;
    const chip = chipsIn(view.state, range.head, range.head).find((c) =>
      backward ? c.to === range.head : c.from === range.head,
    );
    if (!chip) return false;
    view.dispatch({ selection: EditorSelection.range(backward ? chip.to : chip.from, backward ? chip.from : chip.to) });
    return true;
  };

  return [
    chips,
    Prec.high(
      keymap.of([
        { key: "Backspace", run: (view) => selectChip(view, true) },
        { key: "Delete", run: (view) => selectChip(view, false) },
      ]),
    ),
  ];
}

/** A key being typed after `@` or `[[`, which the key list completes. */
export interface ChipTrigger {
  /** Where the typed trigger starts and ends; picking a key replaces it. */
  from: number;
  to: number;
  /** What was typed after the trigger, for the search. */
  query: string;
}

/**
 * The key being typed at the cursor, if any: `[[` then key characters, or
 * `@` at the start of a word (so `admin@203.0.113.7` is not one).
 */
export function chipTrigger(state: EditorState): ChipTrigger | null {
  const range = state.selection.main;
  if (!range.empty) return null;
  const line = state.doc.lineAt(range.head);
  const before = line.text.slice(0, range.head - line.from);
  const after = line.text.slice(range.head - line.from);
  const bracket = /\[\[([A-Za-z0-9_.-]*)$/.exec(before);
  if (bracket) {
    const closing = after.startsWith("]]") ? 2 : 0;
    return { from: range.head - bracket[0].length, to: range.head + closing, query: bracket[1] };
  }
  const at = /(?:^|[\s([{,;])@([A-Za-z0-9_.-]*)$/.exec(before);
  if (at) {
    return { from: range.head - at[1].length - 1, to: range.head, query: at[1] };
  }
  return null;
}
