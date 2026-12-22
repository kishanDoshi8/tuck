// Web links in notes (docs/SPEC.md, "Notes", Links): `https://…` in the text
// is underlined, and Ctrl+click opens it in the default browser. The app
// opens only http and https links (tuck_core::notes::web_link); a plain
// click places the cursor as in any text, so links stay easy to edit.
import type { EditorState, Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";

/** A web link: scheme, then anything up to a space or a character that
 * usually wraps a link in text. */
const LINK = /\bhttps?:\/\/[^\s<>"'`[\]{}|\\^]+/gi;

/** A link found in the text. */
export interface Link {
  from: number;
  to: number;
  url: string;
}

/**
 * The link text without what ends the sentence around it: trailing `.`,
 * `,`, `;`, `:`, `!`, `?`, `*`, `_` and `~`, and a `)` that closes a
 * bracket opened before the link, as in "(see https://example.com)".
 */
export function trimLink(text: string): string {
  let end = text.length;
  for (;;) {
    const last = text[end - 1];
    if (/[.,;:!?*_~]/.test(last)) {
      end -= 1;
    } else if (last === ")") {
      const part = text.slice(0, end);
      const opened = part.split("(").length - 1;
      const closed = part.split(")").length - 1;
      if (closed <= opened) break;
      end -= 1;
    } else {
      break;
    }
  }
  return text.slice(0, end);
}

/** The links on `text`, a line starting at `offset`. */
export function linksIn(text: string, offset = 0): Link[] {
  const links: Link[] = [];
  for (const match of text.matchAll(LINK)) {
    const url = trimLink(match[0]);
    // `https://` alone, or cut down to it, is not a link.
    if (!/^https?:\/\/[^/?#]/i.test(url)) continue;
    const from = offset + (match.index ?? 0);
    links.push({ from, to: from + url.length, url });
  }
  return links;
}

/** The link at `pos`, if any (its ends included). */
function linkAt(state: EditorState, pos: number): Link | null {
  const line = state.doc.lineAt(pos);
  return linksIn(line.text, line.from).find((link) => pos >= link.from && pos <= link.to) ?? null;
}

const linkMark = Decoration.mark({ class: "note-link", attributes: { title: "Ctrl+click to open" } });

/**
 * The links, as an editor extension. `onOpen` runs on Ctrl+click on one.
 * While Ctrl is held the editor gets the `ctrl-held` class, so links show a
 * hand pointer, as in code editors.
 */
export function noteLinks(onOpen: (url: string) => void): Extension {
  const build = (view: EditorView): DecorationSet => {
    const ranges = [];
    for (const { from, to } of view.visibleRanges) {
      for (let pos = from; pos <= to; ) {
        const line = view.state.doc.lineAt(pos);
        for (const link of linksIn(line.text, line.from)) ranges.push(linkMark.range(link.from, link.to));
        pos = line.to + 1;
      }
    }
    return Decoration.set(ranges);
  };
  const links = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = build(view);
      }
      update(update: ViewUpdate) {
        if (update.docChanged || update.viewportChanged) this.decorations = build(update.view);
      }
    },
    { decorations: (plugin) => plugin.decorations },
  );
  const ctrlHeld = (view: EditorView, held: boolean) => view.dom.classList.toggle("ctrl-held", held);
  return [
    links,
    EditorView.domEventHandlers({
      mousedown: (event, view) => {
        if (event.button !== 0 || !event.ctrlKey || event.altKey || event.shiftKey) return false;
        const pos = view.posAtCoords({ x: event.clientX, y: event.clientY }, false);
        const link = linkAt(view.state, pos);
        // posAtCoords also answers for a click past the end of the line.
        const target = event.target instanceof Element ? event.target.closest(".note-link") : null;
        if (!link || !target) return false;
        event.preventDefault();
        onOpen(link.url);
        return true;
      },
      keydown: (event, view) => {
        ctrlHeld(view, event.key === "Control" || event.ctrlKey);
        return false;
      },
      keyup: (event, view) => {
        ctrlHeld(view, event.key !== "Control" && event.ctrlKey);
        return false;
      },
      mousemove: (event, view) => {
        ctrlHeld(view, event.ctrlKey);
        return false;
      },
      blur: (_event, view) => {
        ctrlHeld(view, false);
        return false;
      },
    }),
  ];
}
