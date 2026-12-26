/** The app's fonts and light or dark look, given to the editors from outside. */
import { encode } from "./office";

type Ask = (method: string, params: object) => Promise<unknown>;

const themes: Record<string, (dark: boolean) => { command: string; params: object }> = {
  wordcraft: (dark) => ({
    command: "ui.theme",
    params: { value: dark ? "dark" : "light" },
  }),
  gridcraft: (dark) => ({
    command: "view.theme",
    params: { mode: dark ? "dark" : "light" },
  }),
  deckcraft: (dark) => ({ command: "view.dark", params: { on: dark } }),
};

export const isDark = () =>
  (document.documentElement.dataset.theme ?? localStorage.getItem("appearance")) ===
  "dark";

const GRID = "gridcraft.ui";
/** GridCraft's stored settings with the app's look in them. */
export function gridSettings(text: string | null, dark: boolean) {
  let kept: unknown;
  try {
    kept = JSON.parse(text ?? "{}");
  } catch {
    // GridCraft ignores settings it cannot read, so start again.
  }
  const own = kept && typeof kept === "object" && !Array.isArray(kept) ? kept : {};
  return JSON.stringify({ ...own, dark, systemTheme: false });
}

/** Call before GridCraft loads, which is when it reads its settings. */
export function prepareGrid() {
  localStorage.setItem(GRID, gridSettings(localStorage.getItem(GRID), isDark()));
}

/** Set the look now and whenever the person switches it. Returns a stop. */
export function followTheme(app: string, ask: Ask) {
  const set = async () => {
    try {
      await ask("engine.execute", themes[app](isDark()));
    } catch (e) {
      console.error(e);
    }
  };
  void set();
  const watch = new MutationObserver(set);
  watch.observe(document.documentElement, { attributeFilter: ["data-theme"] });
  return () => watch.disconnect();
}

/** The editors come without Arabic letters and would draw empty boxes. Carlito
    and Liberation Sans are as wide as Calibri and Arial, so lines and pages
    break where they do in Office. */
const fonts = [
  "NotoSansArabic-Regular.ttf",
  "NotoSansArabic-Bold.ttf",
  "Carlito-Regular.ttf",
  "Carlito-Bold.ttf",
  "LiberationSans-Regular.ttf",
  "LiberationSans-Bold.ttf",
];

export async function addFonts(app: string, ask: Ask) {
  // GridCraft has no way to add a font.
  if (app === "gridcraft") return;
  const run = (command: string, params: object) =>
    ask("engine.execute", { command, params });
  // WordCraft keeps added fonts for the next time.
  const kept =
    app === "wordcraft"
      ? ((await run("font.list", {})) as { fonts: { file: string }[] }).fonts.map(
          (f) => f.file,
        )
      : [];
  const add = async (name: string) => {
    const file = await fetch(`/fonts/${name}`);
    if (!file.ok) throw new Error(`${name} is missing from this build.`);
    const data = encode(new Uint8Array(await file.arrayBuffer()));
    // Refused when the editor still has it from last time, which is fine.
    await run("font.add", { name, data }).catch(() => undefined);
  };
  const done = await Promise.allSettled(
    fonts.filter((name) => !kept.includes(name)).map(add),
  );
  // One missing file must not cost the others.
  for (const one of done) if (one.status === "rejected") console.error(one.reason);
}
