import { expect, test } from "vitest";
import { reopen } from "./reopen";

/** Just enough of DeckCraft: a list of documents, the last one opened in front. */
function deck(opens: boolean) {
  let docs = [{ path: "a.pptx", version: 2 }];
  let active = 0;
  const ask = async (_: string, request: object) => {
    const { command, params } = request as { command: string; params: { index: number } };
    if (command === "window.next") active = params.index;
    if (command === "file.close") {
      docs = docs.filter((_, i) => i !== active);
      active = docs.length - 1;
    }
    return {
      documents: docs.map(({ path }, index) => ({
        path,
        index,
        dirty: false,
        active: index === active,
      })),
    };
  };
  const send = () => {
    if (opens) active = docs.push({ path: "a.pptx", version: 1 }) - 1;
  };
  return { ask, send, versions: () => docs.map((d) => d.version) };
}

test("only the restored version stays open", async () => {
  const { ask, send, versions } = deck(true);
  expect(await reopen("deckcraft", ask, "a.pptx", send)).toBe(true);
  expect(versions()).toEqual([1]);
});

test("an editor that ignores the file has to be restarted", async () => {
  const { ask, send, versions } = deck(false);
  expect(await reopen("deckcraft", ask, "a.pptx", send)).toBe(false);
  expect(versions()).toEqual([2]);
});
