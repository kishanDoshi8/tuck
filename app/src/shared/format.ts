// Dates for the details pane and the notes list, in the user's locale and time zone.

const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 24 * 3600_000],
  ["month", 30 * 24 * 3600_000],
  ["week", 7 * 24 * 3600_000],
  ["day", 24 * 3600_000],
  ["hour", 3600_000],
  ["minute", 60_000],
];

/** E.g. "6 Dec 2026, 14:05". */
export function formatTime(ms: number): string {
  return dateTime.format(new Date(ms));
}

/** E.g. "in 3 days", "2 months ago", "now". */
export function fromNow(ms: number, now = Date.now()): string {
  const diff = ms - now;
  for (const [unit, size] of UNITS) {
    if (Math.abs(diff) >= size) return relative.format(Math.round(diff / size), unit);
  }
  return relative.format(0, "minute");
}

const DATE = /^@?(\d{4})-(\d{2})-(\d{2})$/;

/** `[year, month, day]` if `text` is an expiry date like 2027-03-31. */
export function expiryDate(text: string): [number, number, number] | null {
  const match = DATE.exec(text.trim());
  return match ? [Number(match[1]), Number(match[2]), Number(match[3])] : null;
}
