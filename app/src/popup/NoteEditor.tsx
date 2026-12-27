import { useEffect, useImperativeHandle, useRef, type Ref } from "react";
import { history, historyKeymap, insertNewline, standardKeymap } from "@codemirror/commands";
import { Compartment, EditorState, Prec, type Extension } from "@codemirror/state";
import { EditorView, keymap, placeholder as placeholderText } from "@codemirror/view";
import { chipTrigger, keyChips, type ChipTrigger } from "./keyChips";
import { noteLinks } from "./links";
import { markdownEditing, markdownFormatting, startBlock } from "./markdown";
import { slashTrigger, type SlashTrigger } from "./slash";
import { markdownTables } from "./tables";

/** What the notes view can do with the editor. */
export interface NoteEditorHandle {
  focus(): void;
  /** Puts the cursor at the end of the note and scrolls to it. */
  cursorToEnd(): void;
  /** Replaces part of the text as one undoable change. */
  replace(from: number, to: number, insert: string): void;
  /** Replaces part of the text and puts the cursor after the new text. */
  insert(from: number, to: number, text: string): void;
  /** The character after `pos`, or "" at the end of the note. */
  charAt(pos: number): string;
  /** Where `pos` is on screen, to place the key list under it. */
  coordsAt(pos: number): { left: number; top: number; bottom: number } | null;
  /** Writes the block a slash command starts in place of `/word` (see slash.ts). */
  startBlock(id: string, from: number, to: number): void;
}

interface Props {
  ref?: Ref<NoteEditorHandle>;
  /** Changes when another note is shown: `text` replaces the editor's text
   * and the undo history starts over, so Ctrl+Z never brings back another note. */
  docKey: number;
  /** The note's current text. Read when the editor is created and when
   * docKey changes; the editor owns the text in between. */
  text: string;
  readOnly: boolean;
  /** Markdown formatted as it is typed (the notes formatting setting). */
  formatting: boolean;
  placeholder: string;
  onChange: (text: string) => void;
  /** Runs before the editor's own keys; calling preventDefault keeps the key
   * from the editor (and tells the popup the key was used). */
  onKeyDown: (event: KeyboardEvent) => void;
  /** Pasted text and where it goes, before it is inserted. */
  onPaste: (text: string, at: number) => void;
  /** A key chip was clicked. */
  onOpenChip: (key: string) => void;
  /** The key being typed after `@` or `[[` changed (null: none). */
  onTrigger: (trigger: ChipTrigger | null) => void;
  /** Copies a code block's text (its copy button, or Ctrl+Shift+C). */
  onCopyCode: (text: string) => Promise<void>;
  /** A web link was Ctrl+clicked. */
  onOpenLink: (url: string) => void;
  /** The `/word` being typed at the start of a line changed (null: none). */
  onSlash: (trigger: SlashTrigger | null) => void;
}

/**
 * The note text field (docs/SPEC.md, "Notes"), on CodeMirror, so vault keys
 * show as chips (see keyChips). The text is the file's text, unchanged.
 *
 * Only the plain editing keys are bound (arrows, Home/End, Backspace, Enter,
 * select all, undo/redo), plus the Markdown helpers in markdown.ts (Enter,
 * Shift+Enter, Tab and Shift+Tab, Ctrl+Enter for checkboxes, Ctrl+B and Ctrl+I,
 * Alt+arrows to move lines, Ctrl+Shift+F and Ctrl+Shift+C in a code block), and Ctrl+click on
 * a web link (links.ts). The slash menu (slash.ts) is the notes view's. Esc and Ctrl+/ belong to the
 * popup, and the notes view sees every key first, so CodeMirror's default
 * keymap is not used.
 */
export function NoteEditor(props: Props) {
  const { ref, docKey, text, readOnly, formatting, placeholder } = props;
  const { onChange, onKeyDown, onPaste, onOpenChip, onTrigger, onCopyCode, onOpenLink, onSlash } = props;
  const parent = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const settings = useRef(new Compartment());
  // The latest callbacks, read by the editor, which is built once.
  const handlers = useRef({ onChange, onKeyDown, onPaste, onOpenChip, onTrigger, onCopyCode, onOpenLink, onSlash });
  handlers.current = { onChange, onKeyDown, onPaste, onOpenChip, onTrigger, onCopyCode, onOpenLink, onSlash };
  const formatted = useRef([markdownFormatting((code) => handlers.current.onCopyCode(code)), markdownTables()]);

  const configured = (): Extension => [
    EditorState.readOnly.of(readOnly),
    EditorView.editable.of(!readOnly),
    placeholderText(placeholder),
    formatting ? formatted.current : [],
  ];

  const stateFor = (doc: string) =>
    EditorState.create({
      doc,
      extensions: [
        Prec.highest(
          EditorView.domEventHandlers({
            keydown: (event) => {
              handlers.current.onKeyDown(event);
              return event.defaultPrevented;
            },
            paste: (event, editor) => {
              const pasted = event.clipboardData?.getData("text") ?? "";
              handlers.current.onPaste(pasted, editor.state.selection.main.from);
              return false;
            },
          }),
        ),
        history(),
        // Tab is markdownEditing's (it types a tab outside lists and code).
        keymap.of([
          // A plain line break; the standard Enter copies the line's indentation.
          { key: "Enter", run: insertNewline, shift: insertNewline },
          ...standardKeymap,
          ...historyKeymap,
        ]),
        EditorView.lineWrapping,
        EditorView.contentAttributes.of({ "aria-label": "Note", "aria-multiline": "true", spellcheck: "false" }),
        keyChips((key) => handlers.current.onOpenChip(key)),
        noteLinks((url) => handlers.current.onOpenLink(url)),
        markdownEditing((code) => handlers.current.onCopyCode(code)),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) handlers.current.onChange(update.state.doc.toString());
          if (update.docChanged || update.selectionSet || update.focusChanged) {
            handlers.current.onTrigger(update.view.hasFocus ? chipTrigger(update.state) : null);
            handlers.current.onSlash(update.view.hasFocus ? slashTrigger(update.state) : null);
          }
        }),
        settings.current.of(configured()),
      ],
    });

  // React (in development) takes the editor down and builds it again right
  // after it first appears; the text, cursor, undo history and focus carry over.
  const shownKey = useRef(docKey);
  const kept = useRef<{ docKey: number; state: EditorState; focused: boolean } | null>(null);
  useEffect(() => {
    if (!parent.current) return;
    const carried = kept.current?.docKey === shownKey.current ? kept.current : null;
    kept.current = null;
    const editor = new EditorView({ parent: parent.current, state: carried?.state ?? stateFor(text) });
    view.current = editor;
    if (carried?.focused) editor.focus();
    return () => {
      kept.current = { docKey: shownKey.current, state: editor.state, focused: editor.hasFocus };
      editor.destroy();
      view.current = null;
    };
    // Built once; docKey and the settings are applied by the effects below.
  }, []);

  useEffect(() => {
    if (!view.current || shownKey.current === docKey) return;
    shownKey.current = docKey;
    view.current.setState(stateFor(text));
    // The text belongs to this docKey only.
  }, [docKey]);

  useEffect(() => {
    view.current?.dispatch({ effects: settings.current.reconfigure(configured()) });
    // configured() reads exactly these.
  }, [readOnly, formatting, placeholder, docKey]);

  useImperativeHandle(
    ref,
    () => ({
      focus: () => view.current?.focus(),
      cursorToEnd: () => {
        const editor = view.current;
        if (!editor) return;
        const end = editor.state.doc.length;
        editor.dispatch({ selection: { anchor: end }, scrollIntoView: true });
      },
      replace: (from, to, insert) => {
        view.current?.dispatch({ changes: { from, to, insert }, userEvent: "input" });
      },
      insert: (from, to, inserted) => {
        view.current?.dispatch({
          changes: { from, to, insert: inserted },
          selection: { anchor: from + inserted.length },
          userEvent: "input",
          scrollIntoView: true,
        });
      },
      charAt: (pos) => view.current?.state.sliceDoc(pos, pos + 1) ?? "",
      coordsAt: (pos) => view.current?.coordsAtPos(pos) ?? null,
      startBlock: (id, from, to) => {
        if (view.current) startBlock(view.current, id, from, to);
      },
    }),
    [],
  );

  // Formatted notes are set in the UI font (styles.css); plain Markdown stays mono.
  return <div ref={parent} className={formatting ? "note-editor note-formatted" : "note-editor"} />;
}
