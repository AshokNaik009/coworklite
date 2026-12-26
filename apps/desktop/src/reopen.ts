type Ask = (method: string, params: object) => Promise<unknown>;
/** One open document. DeckCraft has no lasting ids, so there `id` is its place in the list. */
type Open = { id: number; name: string; dirty: boolean; active: boolean };

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

async function listOpen(app: string, run: Ask): Promise<Open[]> {
  if (app === "gridcraft") {
    const rows = (await run("window.list", {})) as {
      doc: number;
      title: string;
      dirty: boolean;
      active: boolean;
    }[];
    // One row per window, and a workbook can have several.
    return [...new Set(rows.map((row) => row.doc))].map((doc) => {
      const mine = rows.filter((row) => row.doc === doc);
      return {
        id: doc,
        name: mine[0].title,
        dirty: mine[0].dirty,
        active: mine.some((row) => row.active),
      };
    });
  }
  const { documents } = (await run(
    app === "wordcraft" ? "view.switchWindows" : "file.list",
    {},
  )) as {
    documents: {
      id?: number;
      index?: number;
      path?: string | null;
      dirty: boolean;
      active: boolean;
    }[];
  };
  return documents.map(({ id, index, path, dirty, active }) => ({
    id: (id ?? index)!,
    name: path ?? "",
    dirty,
    active,
  }));
}

/**
 * Put another version of the file in an editor that is already running.
 * The editors open a file beside the ones they have, so the old one is closed
 * afterwards. False when the editor does not end with only the new file open:
 * it must then be started again.
 */
export async function reopen(
  app: string,
  ask: Ask,
  name: string,
  send: () => void,
): Promise<boolean> {
  const run: Ask = (command, params) => ask("engine.execute", { command, params });
  const before = await listOpen(app, run);
  send();
  let now = before;
  // Each answer is a drawn frame, and a sent file opens on the next one.
  for (let tries = 0; now.length <= before.length; tries++) {
    if (tries === 40) return false;
    await pause(50);
    now = await listOpen(app, run);
  }
  const fresh = now[now.length - 1];
  if (
    now.length !== before.length + 1 ||
    !fresh.active ||
    // Places in DeckCraft's list always match; ids must be new.
    (app !== "deckcraft" && before.some((old) => old.id === fresh.id))
  )
    return false;
  for (const old of before) {
    if (app === "wordcraft")
      await run("file.closeDocument", { id: old.id, force: true });
    else if (app === "gridcraft") {
      await run("window.activate", { doc: old.id });
      await run("file.close", { document: true, force: true });
    } else {
      // The oldest is always first, and closing it moves the rest up.
      await run("window.next", { index: 0 });
      await run("file.close", {});
    }
  }
  const [left, ...others] = await listOpen(app, run);
  return (
    !others.length &&
    !!left?.active &&
    !left.dirty &&
    left.name === name &&
    (app === "deckcraft" || left.id === fresh.id)
  );
}
