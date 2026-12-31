// The line under a note's title (docs/SPEC.md, "Notes", Header): when it was
// last edited and how many words it has.
import { imageLine } from "./images";
import { fromNow } from "../shared/format";

/** Markdown marks at the start of a line: headings, quotes, list markers
 * and checkboxes, which are not words. */
const LINE_MARKS = /^[ \t]*(?:#{1,6} |> ?|(?:[-*+]|\d{1,9}[.)])[ \t]+(?:\[[ xX]\][ \t]+)?)/;

/**
 * The words in a note: runs of text with a letter or digit in them, after
 * the line marks are taken off. A key chip `[[github.work.token]]` counts as
 * one word, and code fences, rules and lone marks count as none.
 */
export function wordCount(text: string): number {
  let count = 0;
  for (const line of text.split("\n")) {
    // An image's Markdown is not words the note says.
    if (imageLine(line)) continue;
    for (const word of line.replace(LINE_MARKS, "").split(/\s+/)) {
      if (/[\p{L}\p{N}]/u.test(word)) count += 1;
    }
  }
  return count;
}

/** "Edited just now", "Edited 5 minutes ago", for a time in milliseconds. */
export function editedLabel(ms: number, now = Date.now()): string {
  return now - ms < 60_000 ? "Edited just now" : `Edited ${fromNow(ms, now)}`;
}

/** "1 word", "340 words". */
export function wordsLabel(count: number): string {
  return `${count.toLocaleString()} ${count === 1 ? "word" : "words"}`;
}
