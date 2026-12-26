import { expect, test } from "vitest";
import { placeOf, wordSettings, type Seen } from "./word";

const seen = (...tops: number[]): Seen => ({
  pages: tops.map((y) => [36, y, 641, 829.5]),
  canvasRect: [0, 158, 695, 489],
});

test("finds the place in a document from the pages on screen", () => {
  expect(placeOf(seen(194), 2, 0)).toEqual({ at: 0, room: 1242 });
  const end = placeOf(seen(-200.5), 2, 0)!;
  expect(Math.abs(end.at - end.room)).toBeLessThan(1);
  // The same picture in a longer document is told apart by where it was.
  expect(placeOf(seen(0), 9, 1000)!.at).toBeCloseTo(194 + 847.5);
  expect(placeOf(seen(0), 9, 3600)!.at).toBeCloseTo(194 + 4 * 847.5);
  // A second page just under the edge is not the first.
  expect(placeOf(seen(158 + 25), 9, 860)!.at).toBeCloseTo(11 + 847.5);
  expect(placeOf({ ...seen(), pages: [] }, 2, 0)).toBeUndefined();
});

test("folds the ribbon side by side and gives the person's choice back", () => {
  const start = 'tab = "Home"\nribbonCollapsed = false\nshowDiscord = true\n[ribbon]\na = 1\n';
  const both = wordSettings(start, null, true, true);
  expect(both.text).toContain("ribbonCollapsed = true");
  expect(both.text).toContain("showDiscord = false");
  expect(both.own).toBe("false");
  // The second editor must not mistake the fold for the person's choice.
  expect(wordSettings(both.text, both.own, true, true).own).toBe("false");
  const back = wordSettings(both.text, both.own, false, false);
  expect(back.text).toContain("ribbonCollapsed = false");
  expect(back.own).toBeNull();
  expect(wordSettings("[ribbon]\n", null, false, false).text).toBe(
    'showDiscord = false\ntheme = "light"\n[ribbon]\n',
  );
  // The app's look, not the system's.
  expect(both.text).toContain('theme = "dark"');
  expect(back.text).toContain('theme = "light"');
  expect(back.text).not.toContain('theme = "dark"');
});
