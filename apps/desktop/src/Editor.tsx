import {
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  type Ref,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle } from "lucide-react";
import { decode, editorFor, encode } from "./office";

type Api = {
  request(method: string, params: object): Promise<unknown>;
};
export type EditorHandle = {
  request: Api["request"];
  /** The file as it stands in the editor, base64. */
  save(): Promise<string>;
};
type Props = {
  id: string;
  ref: Ref<EditorHandle>;
  arabic: boolean;
  onDirty: (dirty: boolean) => void;
  onReady: () => void;
  /** Save was chosen inside the editor. */
  onSave: (data: string) => void;
};

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** WordCraft, GridCraft or DeckCraft, running inside this window. */
export function Editor({
  id,
  ref,
  arabic,
  onDirty,
  onReady,
  onSave,
}: Props) {
  const frame = useRef<HTMLIFrameElement>(null);
  const waiting = useRef<((data: string) => void) | null>(null);
  const events = useRef({ onDirty, onReady, onSave });
  events.current = { onDirty, onReady, onSave };
  const [file, setFile] = useState<{ name: string; data: string }>();
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [error, setError] = useState("");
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
  }));
  useEffect(() => {
    let live = true;
    invoke<{ name: string; data: string }>("document_bytes", { data: { id } })
      .then((found) => live && setFile(found))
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
    const fail = (text: string) => {
      if (!live) return;
      setError(text);
      setState("failed");
    };
    const open = async () => {
      const bytes = decode(file.data);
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
      if (message?.type === `${app.id}:ready`) void open();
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
      clearTimeout(slow);
      window.removeEventListener("message", listen);
    };
  }, [file]);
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
