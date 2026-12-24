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
