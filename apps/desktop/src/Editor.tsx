import {
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  type Ref,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle } from "lucide-react";
import { keepAwake } from "./awake";
import { placeOf, prepareWord, type Place, type Seen } from "./word";
import {
  decode,
  editorFor,
  encode,
  readSelection,
  restoreSelection,
  type Selection,
} from "./office";

type Api = {
  request(method: string, params: object): Promise<unknown>;
};
export type EditorHandle = {
  request: Api["request"];
  /** The file as it stands in the editor, base64. */
  save(): Promise<string>;
  select(raw: Selection["raw"]): Promise<void>;
  /** How far a Word document is scrolled. */
  where(): Promise<Place | undefined>;
  scrollBy(points: number): void;
};
type Props = {
  id: string;
  ref: Ref<EditorHandle>;
  arabic: boolean;
  onDirty: (dirty: boolean) => void;
  onReady: () => void;
  /** Save was chosen inside the editor. */
  onSave: (data: string) => void;
  onSelect?: (selection?: Selection) => void;
  /** The person did something here that may scroll. */
  onMove?: () => void;
  /** One of two documents shown together. */
  sideBySide?: boolean;
  /** Look, scroll and copy, but do not type. */
  reading?: boolean;
};

/** The editors come without Arabic letters and would draw empty boxes. */
async function addArabic(request: Api["request"]) {
  for (const name of ["NotoSansArabic-Regular.ttf", "NotoSansArabic-Bold.ttf"]) {
    const file = await fetch(`/fonts/${name}`);
    if (!file.ok) throw new Error(`${name} is missing from this build.`);
    const data = encode(new Uint8Array(await file.arrayBuffer()));
    // Refused when the editor still has it from last time, which is fine.
    await request("engine.execute", {
      command: "font.add",
      params: { name, data },
    }).catch(() => undefined);
  }
}

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** WordCraft, GridCraft or DeckCraft, running inside this window. */
export function Editor({
  id,
  ref,
  arabic,
  onDirty,
  onReady,
  onSave,
  onSelect,
  onMove,
  sideBySide = false,
  reading,
}: Props) {
  const frame = useRef<HTMLIFrameElement>(null);
  const waiting = useRef<((data: string) => void) | null>(null);
  const events = useRef({ onDirty, onReady, onSave, onSelect, onMove });
  events.current = { onDirty, onReady, onSave, onSelect, onMove };
  const counted = useRef({ pages: 1, at: 0, when: 0 });
  const [file, setFile] = useState<{ name: string; data: string }>();
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const app = file && editorFor(file.name);
  const api = () => {
    const page = frame.current?.contentWindow as
      | (Window & Record<string, Api | undefined>)
      | null
      | undefined;
    const found = app && page?.[app.id];
    if (!found) throw new Error("The editor is not open.");
    return found;
  };
  const save = async () => {
    if (waiting.current) throw new Error("A save is already running.");
    const bytes = new Promise<string>((done) => (waiting.current = done));
    try {
      await api().request("engine.execute", {
        command: "file.save",
        params: {},
      });
      return await Promise.race([
        bytes,
        pause(20000).then(() => {
          throw new Error("The editor did not return the file. Try again.");
        }),
      ]);
    } finally {
      waiting.current = null;
    }
  };
  useImperativeHandle(ref, () => ({
    request: (method, params) => api().request(method, params),
    save,
    select: async (raw) => {
      if (app) await restoreSelection(app.id, (m, p) => api().request(m, p), raw);
    },
    where: async () => {
      if (app?.id !== "wordcraft") return;
      if (Date.now() - counted.current.when > 5000) {
        const { pages } = (await api().request("document.inspect", {})) as {
          pages: number;
        };
        counted.current = { ...counted.current, pages, when: Date.now() };
      }
      const seen = (await api().request("ui.inspect", {})) as Seen;
      const place = placeOf(seen, counted.current.pages, counted.current.at);
      if (place) counted.current.at = place.at;
      return place;
    },
    scrollBy: (points) => {
      const page = frame.current?.contentWindow as typeof window | null;
      const canvas = page?.document.querySelector("canvas");
      if (!page || !canvas) return;
      // The editor scrolls whatever is under the pointer, so put it there.
      const at = {
        clientX: canvas.clientWidth / 2,
        clientY: canvas.clientHeight * 0.6,
        bubbles: true,
        cancelable: true,
      };
      canvas.dispatchEvent(new page.MouseEvent("mousemove", at));
      canvas.dispatchEvent(new page.WheelEvent("wheel", { ...at, deltaY: points }));
    },
  }));
  useEffect(() => {
    let live = true;
    invoke<{ name: string; data: string }>("document_bytes", { data: { id } })
      .then((found) => {
        if (!live) return;
        if (editorFor(found.name)?.id === "wordcraft") prepareWord(sideBySide);
        setFile(found);
      })
      .catch((e) => {
        if (!live) return;
        setError(String(e));
        setState("failed");
      });
    return () => {
      live = false;
    };
  }, [id]);
  useEffect(() => {
    if (!file || !app) return;
    let live = true;
    let opened = false;
    let rest = () => {};
    const fail = (text: string) => {
      if (!live) return;
      setError(text);
      setState("failed");
    };
    const open = async () => {
      const bytes = decode(file.data);
      // GridCraft has no way to add a font.
      if (app.id !== "gridcraft")
        await addArabic((m, p) => api().request(m, p)).catch((e) =>
          console.error(e),
        );
      frame.current?.contentWindow?.postMessage(
        { type: `${app.id}:open`, name: file.name, bytes: bytes.buffer },
        location.origin,
      );
      for (let tries = 0; live && tries < 150; tries++) {
        await pause(100);
        try {
          // Each editor starts empty, so wait until it names this file.
          const found = JSON.stringify(
            app.id === "deckcraft"
              ? await api().request("engine.execute", {
                  command: "file.list",
                  params: {},
                })
              : await api().request("document.inspect", {}),
          );
          if (app.id === "wordcraft" || found.includes(file.name)) {
            if (!live) return;
            opened = true;
            setState("ready");
            events.current.onReady();
            return;
          }
        } catch {
          // Nothing is open until the file has been read.
        }
      }
      fail("The editor could not open this file.");
    };
    const listen = (event: MessageEvent) => {
      if (
        event.source !== frame.current?.contentWindow ||
        event.origin !== location.origin
      )
        return;
      const message = event.data;
      if (message?.type === `${app.id}:ready`) {
        rest = keepAwake(frame.current!.contentWindow!);
        void open();
      }
      if (message?.type === `${app.id}:failed`) fail(String(message.error));
      if (message?.type === `${app.id}:dirty` && opened)
        events.current.onDirty(message.dirty === true);
      if (message?.type === `${app.id}:save`) {
        // Copies such as a PDF are not the document itself.
        if (editorFor(message.name)?.id !== app.id || message.export) return;
        const data = encode(new Uint8Array(message.bytes));
        if (waiting.current) waiting.current(data);
        else events.current.onSave(data);
      }
    };
    window.addEventListener("message", listen);
    const slow = setTimeout(() => {
      if (!opened) fail("The editor took too long to start.");
    }, 60000);
    return () => {
      live = false;
      rest();
      clearTimeout(slow);
      window.removeEventListener("message", listen);
    };
  }, [file, attempt]);
  // The editor is a page of our own, so its events can be heard from here.
  useEffect(() => {
    const page = frame.current?.contentWindow;
    if (state !== "ready" || !page || !app) return;
    let timer: ReturnType<typeof setTimeout>;
    const marked = () => {
      if (!events.current.onSelect) return;
      clearTimeout(timer);
      timer = setTimeout(async () => {
        const found = await readSelection(app.id, (m, p) => api().request(m, p)).catch(
          () => undefined,
        );
        events.current.onSelect?.(found);
      }, 180);
    };
    const moved = (event: Event) => {
      const held = !(event instanceof (page as typeof window).PointerEvent) || event.buttons;
      if (event.isTrusted && held) events.current.onMove?.();
    };
    const moves = ["wheel", "pointerdown", "pointermove", "keydown"];
    const typed = (event: KeyboardEvent) => {
      const moving = /^(Arrow|Page|Home|End|Shift|Meta|Control|Alt)/.test(event.key);
      const copying = (event.metaKey || event.ctrlKey) && /^[acf]$/i.test(event.key);
      if (moving || copying) return;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    page.addEventListener("pointerup", marked, true);
    page.addEventListener("keyup", marked, true);
    for (const name of moves)
      page.addEventListener(name, moved, { capture: true, passive: true });
    if (reading) page.addEventListener("keydown", typed, true);
    return () => {
      clearTimeout(timer);
      page.removeEventListener("pointerup", marked, true);
      page.removeEventListener("keyup", marked, true);
      for (const name of moves) page.removeEventListener(name, moved, true);
      page.removeEventListener("keydown", typed, true);
    };
  }, [state, reading]);
  return (
    <div className="editorFrame">
      {app && state !== "failed" && (
        <iframe
          ref={frame}
          title={app.name}
          src={`/editors/${app.id}/index.html?host=parent&author=${encodeURIComponent("Cowork Lite user")}`}
        />
      )}
      {state !== "ready" && (
        <div className="editorState" role="status">
          {state === "failed" ? (
            <>
              <AlertTriangle />
              <strong>
                {arabic ? "تعذر فتح المحرر" : "The editor could not open"}
              </strong>
              <p dir="auto">{error}</p>
              <p>
                {arabic
                  ? "ما زال بإمكانك استخدام المساعد والتصدير."
                  : "The assistant and Export still work on this file."}
              </p>
              {file && (
                <button
                  className="border"
                  onClick={() => {
                    setState("loading");
                    setAttempt(attempt + 1);
                  }}
                >
                  {arabic ? "حاول مرة أخرى" : "Try again"}
                </button>
              )}
            </>
          ) : arabic ? (
            "جار فتح المستند…"
          ) : (
            `Opening in ${app?.name ?? "the editor"}…`
          )}
        </div>
      )}
    </div>
  );
}
