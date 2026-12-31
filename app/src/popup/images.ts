// Images in notes (docs/SPEC.md, "Notes", Images; ADR 0014). A line that is
// only `![alt](attachments/NAME)` is drawn as the image while the cursor is
// elsewhere, and shown as its text while the cursor is on it. Only images in
// the notes folder's attachments folder are shown: a web address is never
// loaded, so a note cannot make a connection or tell anyone it was opened.
import { StateField, type EditorState, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import { readNoteImage } from "../shared/api";
import { inCodeBlock } from "./markdown";

/** The same rules as `tuck_core::notes::image_line` and `is_image_name`. */
const IMAGE_LINE = /^\s*!\[([^\]]*)\]\(attachments\/([A-Za-z0-9_-][A-Za-z0-9._-]*\.(?:png|jpg|gif|webp))\)\s*$/;

/** The image a line shows, or null. */
export function imageLine(text: string): { alt: string; name: string } | null {
  const match = IMAGE_LINE.exec(text);
  if (!match || match[2].includes("..") || match[2].length > 200) return null;
  return { alt: match[1], name: match[2] };
}

const TYPES: Record<string, string> = { png: "image/png", jpg: "image/jpeg", gif: "image/gif", webp: "image/webp" };

/** Loaded images as `blob:` URLs, by name, the most recently used last. A
 * few dozen are kept; older ones are released. */
const loaded = new Map<string, Promise<string>>();
const KEEP = 40;

function load(name: string): Promise<string> {
  const known = loaded.get(name);
  if (known) {
    loaded.delete(name);
    loaded.set(name, known);
    return known;
  }
  const url = readNoteImage(name).then((bytes) => {
    const type = TYPES[name.slice(name.lastIndexOf(".") + 1)] ?? "application/octet-stream";
    return URL.createObjectURL(new Blob([bytes], { type }));
  });
  // A failed load is tried again next time (the file may come back).
  url.catch(() => loaded.delete(name));
  loaded.set(name, url);
  while (loaded.size > KEEP) {
    const [oldest, gone] = loaded.entries().next().value as [string, Promise<string>];
    loaded.delete(oldest);
    gone.then((old) => URL.revokeObjectURL(old), () => {});
  }
  return url;
}

class ImageWidget extends WidgetType {
  constructor(
    readonly name: string,
    readonly alt: string,
    readonly line: number,
    readonly onOpen: (name: string) => void,
  ) {
    super();
  }
  eq(other: ImageWidget) {
    return other.name === this.name && other.alt === this.alt && other.line === this.line;
  }
  get estimatedHeight() {
    return 200;
  }
  toDOM(view: EditorView) {
    const figure = document.createElement("figure");
    figure.className = "md-image loading";
    figure.title = "Click to edit · Ctrl+click to open";
    const img = document.createElement("img");
    img.alt = this.alt;
    figure.append(img);
    if (this.alt) {
      const caption = document.createElement("figcaption");
      caption.textContent = this.alt;
      figure.append(caption);
    }
    load(this.name).then(
      (url) => {
        img.addEventListener("load", () => {
          figure.classList.remove("loading");
          // The real height replaces the estimate.
          view.requestMeasure();
        });
        img.src = url;
      },
      () => {
        figure.classList.remove("loading");
        figure.classList.add("missing");
        img.remove();
        const note = document.createElement("span");
        note.className = "md-image-missing";
        note.textContent = `Image not found: ${this.name}`;
        figure.prepend(note);
        view.requestMeasure();
      },
    );
    figure.addEventListener("mousedown", (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      if (event.ctrlKey) {
        this.onOpen(this.name);
        return;
      }
      // A click shows the line's text, to edit or delete it.
      const line = view.state.doc.line(Math.min(this.line, view.state.doc.lines));
      view.dispatch({ selection: { anchor: line.to }, scrollIntoView: true });
      view.focus();
    });
    return figure;
  }
  // The image handles its own clicks (above); CodeMirror would otherwise
  // move the cursor on a Ctrl+click too.
  ignoreEvent(event: Event) {
    return event.type === "mousedown";
  }
}

function build(state: EditorState, onOpen: (name: string) => void): DecorationSet {
  const ranges: Range<Decoration>[] = [];
  const { doc, selection } = state;
  for (let n = 1; n <= doc.lines; n += 1) {
    const line = doc.line(n);
    // A cheap test first: most lines have no image.
    if (!line.text.includes("](attachments/")) continue;
    const image = imageLine(line.text);
    if (!image || inCodeBlock(doc, n)) continue;
    if (selection.ranges.some((range) => range.from <= line.to && range.to >= line.from)) continue;
    const widget = new ImageWidget(image.name, image.alt, n, onOpen);
    ranges.push(Decoration.replace({ widget, block: true }).range(line.from, line.to));
  }
  return Decoration.set(ranges, true);
}

/** Images drawn in the note, for the formatting setting. `onOpen` runs on
 * Ctrl+click. A state field, since a block decoration cannot come from a
 * view plugin. */
export function noteImages(onOpen: (name: string) => void): Extension {
  return StateField.define<DecorationSet>({
    create: (state) => build(state, onOpen),
    update: (value, tr) => (tr.docChanged || tr.selection ? build(tr.state, onOpen) : value),
    provide: (field) => EditorView.decorations.from(field),
  });
}
