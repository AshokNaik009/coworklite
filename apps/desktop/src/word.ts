/** Settings and scrolling of the embedded WordCraft, from the outside. */
import { isDark } from "./look";

const FILE = "wordcraft/config.toml";
const OWN = "ribbonBeforeTranslation";

function put(text: string, key: string, value: string) {
  const line = new RegExp(`^${key} = .*$`, "m");
  if (line.test(text)) return text.replace(line, `${key} = ${value}`);
  // Plain keys must come before the first [section].
  const at = text.search(/^\[/m);
  const added = `${key} = ${value}\n`;
  return at < 0 ? text + added : text.slice(0, at) + added + text.slice(at);
}

/** The settings to start with. Side by side the ribbon starts folded, and the
    person's own choice comes back in the full editor. */
export function wordSettings(
  text: string,
  own: string | null,
  sideBySide: boolean,
  dark: boolean,
) {
  const now = /^ribbonCollapsed = (true|false)$/m.exec(text)?.[1] ?? "false";
  let next = put(text || "schema_version = 1\n", "showDiscord", "false");
  next = put(next, "theme", dark ? '"dark"' : '"light"');
  if (sideBySide) next = put(next, "ribbonCollapsed", "true");
  else if (own) next = put(next, "ribbonCollapsed", own);
  return { text: next, own: sideBySide ? (own ?? now) : null };
}

/** Call before WordCraft loads, which is when it reads its settings. */
export function prepareWord(sideBySide: boolean) {
  const next = wordSettings(
    localStorage.getItem(FILE) ?? "",
    localStorage.getItem(OWN),
    sideBySide,
    isDark(),
  );
  localStorage.setItem(FILE, next.text);
  if (next.own) localStorage.setItem(OWN, next.own);
  else localStorage.removeItem(OWN);
}

type Rect = [x: number, y: number, width: number, height: number];
export type Seen = { pages: Rect[]; canvasRect: Rect };
/** `at` of `room` points scrolled. */
export type Place = { at: number; room: number };
const GAP = 18;
const TOP = 36;

/** WordCraft tells which pages are on screen but not their numbers, so the
    last known place decides between them. The first and last page are certain. */
export function placeOf(seen: Seen, count: number, before: number): Place | undefined {
  const [page] = seen.pages;
  if (!page || !seen.canvasRect) return;
  const [, top, , height] = seen.canvasRect;
  const step = page[3] + GAP;
  const last = seen.pages[seen.pages.length - 1];
  const from = top - page[1] + TOP;
  let index = Math.round((before - from) / step);
  // Any lower page this far down would show the end of the one above it.
  if (page[1] > top + TOP - 4) index = 0;
  else if (last[1] + last[3] + GAP < top + height + 1)
    index = count - seen.pages.length;
  index = Math.min(Math.max(index, 0), count - seen.pages.length);
  return {
    at: from + index * step,
    room: Math.max(count * step - height + TOP, 0),
  };
}
