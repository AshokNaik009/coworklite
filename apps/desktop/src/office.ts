const editors = {
  docx: { id: "wordcraft", name: "WordCraft" },
  xlsx: { id: "gridcraft", name: "GridCraft" },
  pptx: { id: "deckcraft", name: "DeckCraft" },
};
export type Extension = keyof typeof editors;

export function extensionOf(name: string): Extension | undefined {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  return Object.hasOwn(editors, ext) ? (ext as Extension) : undefined;
}
export function editorFor(name: string) {
  const ext = extensionOf(name);
  return ext && editors[ext];
}

export function decode(data: string) {
  const text = atob(data);
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
  return bytes;
}
export function encode(bytes: Uint8Array) {
  let text = "";
  // One call per block: a whole file would overflow the argument limit.
  for (let i = 0; i < bytes.length; i += 0x8000)
    text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

type Ask = (method: string, params: object) => Promise<unknown>;
/** What is marked in an editor, in that editor's own terms. */
export type Selection = {
  raw: Record<string, unknown>;
  label: string;
  /** A single cell is always "selected", so it is only offered. */
  offer?: boolean;
};
type Point = [number, number];
type Marked = {
  slide: number;
  shapes: number[];
  text?: { shape: number; anchor: Point; caret: Point; cell?: Point; notes?: boolean } | null;
};

export async function readSelection(
  app: string,
  ask: Ask,
): Promise<Selection | undefined> {
  const found = (await ask("document.inspect", {})) as {
    selection: unknown;
    activeSheet: number;
    sheets: { name: string }[];
  };
  if (app === "wordcraft") {
    const raw = found.selection as {
      text: string;
      anchor: { story: unknown };
      focus: object;
    };
    if (!raw.text.trim() || raw.anchor.story !== "body") return;
    return { raw: { anchor: raw.anchor, focus: raw.focus }, label: raw.text };
  }
  if (app === "gridcraft") {
    const range = String(found.selection);
    const sheet = found.sheets[found.activeSheet]?.name;
    if (!sheet) return;
    return {
      raw: { sheet, range },
      label: `${sheet}!${range}`,
      offer: !/[:,]/.test(range),
    };
  }
  const { slide, shapes, text } = found.selection as Marked;
  if (text ? String(text.anchor) === String(text.caret) || text.notes : !shapes.length)
    return;
  const page = (await ask("engine.execute", {
    command: "slide.inspect",
    params: { index: slide },
  })) as { shapes?: { id: number; text?: unknown }[] };
  const words = page.shapes?.find((s) => s.id === (text?.shape ?? shapes[0]))?.text;
  let label = typeof words === "string" ? words : "";
  if (label && text && !text.cell) {
    const [a, b] = [text.anchor, text.caret].sort((x, y) => x[0] - y[0] || x[1] - y[1]);
    const lines = label.split("\n").slice(a[0], b[0] + 1).map((l) => [...l]);
    lines[lines.length - 1] = lines[lines.length - 1]?.slice(0, b[1]) ?? [];
    lines[0] = lines[0]?.slice(a[1]) ?? [];
    label = lines.map((l) => l.join("")).join("\n");
  }
  return {
    raw: { slide, shapes, text: text ?? null },
    label: label.trim() || `Slide ${slide + 1}`,
  };
}

/** Mark the same text again, so the next request can be about it too. */
export async function restoreSelection(app: string, ask: Ask, raw: Selection["raw"]) {
  const run = (command: string, params: object) =>
    ask("engine.execute", { command, params });
  if (app === "wordcraft") await run("select.range", raw);
  else if (app === "gridcraft") await run("selection.set", raw);
  else {
    const { slide, shapes, text } = raw as Marked;
    await run("slide.go", { index: slide });
    if (!text) return void (await run("edit.select", { ids: shapes }));
    await run("text.edit", { id: text.shape, ...(text.cell && { cell: text.cell }) });
    await run("text.select", { anchor: text.anchor, caret: text.caret });
  }
}
