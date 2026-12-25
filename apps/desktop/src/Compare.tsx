import { useImperativeHandle, useRef, useState, type Ref } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  FileText,
  FolderOpen,
  Languages,
  Link2,
  Link2Off,
  Save,
  X,
} from "lucide-react";
import { Editor, type EditorHandle } from "./Editor";

export type Doc = {
  id: string;
  title: string;
  document: string;
  revision: string;
  origin?: string | null;
};
type Props = {
  arabic: boolean;
  jobs: Doc[];
  busy: boolean;
  ref: Ref<{ flush(): Promise<void> }>;
  perform: (work: () => Promise<void>) => Promise<void>;
  onChanged: () => Promise<void>;
  onNotice: (text: string) => void;
  /** Continue with one document in the full editor. */
  onOpen: (id: string) => Promise<void>;
  /** The document this was opened from. */
  original?: Doc;
  onBack: () => void;
};
const call = <T,>(cmd: string, data: object = {}) => invoke<T>(cmd, { data });

/** Translation mode: the original on one side, its translation on the other. */
export function Compare({
  arabic,
  jobs,
  busy,
  ref,
  perform,
  onChanged,
  onNotice,
  onOpen,
  original,
  onBack,
}: Props) {
  const t = (en: string, ar: string) => (arabic ? ar : en);
  const [docs, setDocs] = useState<[Doc?, Doc?]>([original]);
  const [linked, setLinked] = useState(true);
  const [dirty, setDirty] = useState(false);
  const panes = [useRef<EditorHandle>(null), useRef<EditorHandle>(null)] as const;
  // The side the person moves leads, and the other goes to the same part of its
  // document. Copying the wheel instead would drift: the lengths differ.
  const lead = useRef({ side: 0, until: 0, running: false, linked });
  lead.current.linked = linked;
  const follow = async (side: number) => {
    const now = lead.current;
    now.until = Date.now() + 400;
    now.side = side;
    if (now.running || !now.linked) return;
    now.running = true;
    try {
      let led = -1;
      let start = 0;
      let sent = 0;
      let goal: number | undefined;
      while (now.linked && Date.now() < now.until) {
        const from = panes[now.side].current;
        const to = panes[1 - now.side].current;
        const [a, b] = await Promise.all([from?.where(), to?.where()]);
        if (!a || !b || !to) return;
        if (led !== now.side) {
          led = now.side;
          start = a.at;
          sent = b.at;
          goal = undefined;
        }
        if (goal !== undefined || Math.abs(a.at - start) > 1) {
          const next = a.room ? (a.at / a.room) * b.room : 0;
          if (next !== goal) now.until = Date.now() + 400;
          goal = next;
          if (Math.abs(goal - sent) >= 1) to.scrollBy(goal - sent);
          sent = goal;
        }
        await new Promise((done) => setTimeout(done, 16));
      }
      // The editor glides to a stop, so check where it came to rest.
      const to = panes[1 - led]?.current;
      const rest = goal !== undefined && now.linked && (await to?.where());
      if (rest && Math.abs(goal! - rest.at) > 2) to!.scrollBy(goal! - rest.at);
    } catch {
      // A document was closed while it was moving.
    } finally {
      now.running = false;
    }
  };
  const put = (side: number, doc?: Doc) =>
    setDocs(([a, b]) => (side === 0 ? [doc, b] : [a, doc]));
  /** Keep what was typed in the translation as a new version. */
  const flush = async (known?: string): Promise<Doc | undefined> => {
    const doc = docs[1];
    if (!doc || (!known && !dirty)) return doc;
    const data = known ?? (await panes[1].current!.save());
    const updated = await call<Doc>("document_sync", {
      id: doc.id,
      revision: doc.revision,
      data,
    });
    setDirty(false);
    put(1, updated);
    return updated;
  };
  useImperativeHandle(ref, () => ({
    flush: async () => void (await flush()),
  }));
  const pick = (side: number, id?: string) =>
    perform(async () => {
      const doc = await call<Doc>(id ? "job_get" : "document_add", { id });
      if (!/\.docx$/i.test(doc.document))
        throw new Error(
          t(
            "Translation mode works with Word documents.",
            "يعمل وضع الترجمة مع مستندات وورد.",
          ),
        );
      if (doc.id === docs[1 - side]?.id)
        throw new Error(
          t(
            "This document is already open on the other side.",
            "هذا المستند مفتوح في الجهة الأخرى.",
          ),
        );
      put(side, doc);
      if (side === 1) setDirty(false);
      await onChanged();
    });
  const store = (known?: string) =>
    perform(async () => {
      const doc = await flush(known);
      if (!doc) return;
      const r = await call<{ job?: Doc; losses?: string[]; backup?: string }>("job_save", {
        id: doc.id,
        as: !doc.origin,
        name: doc.document,
      });
      if (r.losses)
        throw new Error(
          t(
            `Not saved: the new version would lose ${r.losses.join(", ")}. Open it in the editor to decide.`,
            "لم يتم الحفظ لأن النسخة الجديدة تفقد بعض العناصر. افتح المستند في المحرر.",
          ),
        );
      put(1, r.job);
      onNotice(t("Translation saved", "تم حفظ الترجمة"));
      await onChanged();
    });
  const recent = jobs.filter(
    (j) => /\.docx$/i.test(j.document) && !docs.some((d) => d?.id === j.id),
  );
  const names = [
    [
      t("Original", "الأصل"),
      t("Open the source document", "افتح المستند الأصلي"),
      t(
        "It stays on this side for reading. Nothing you do here changes it.",
        "يبقى في هذه الجهة للقراءة فقط ولا يتغير.",
      ),
    ],
    [
      t("Translation", "الترجمة"),
      t("Open the translated document", "افتح المستند المترجم"),
      t(
        "Correct it right here while you read. Save writes to your file and keeps a backup.",
        "صحح الترجمة هنا أثناء القراءة. يحفظ الزر في ملفك مع نسخة احتياطية.",
      ),
    ],
  ];
  return (
    <div className="compare">
      <div className="toolbar">
        <button
          className="chosen"
          aria-pressed
          title={t("Back to the editor", "العودة إلى المحرر")}
          disabled={busy}
          onClick={onBack}
        >
          <Languages />
          {t("Translation mode", "وضع الترجمة")}
        </button>
        <span className="hint">
          {t(
            "Read both documents side by side.",
            "اقرأ المستندين جنباً إلى جنب.",
          )}
        </span>
        <div className="spacer" />
        <button
          className={linked ? "chosen" : ""}
          aria-pressed={linked}
          title={t(
            "Both documents stay at the same part",
            "يبقى المستندان عند الموضع نفسه",
          )}
          onClick={() => setLinked(!linked)}
        >
          {linked ? <Link2 /> : <Link2Off />}
          {linked
            ? t("Scrolling together", "التمرير معاً")
            : t("Scrolling separately", "التمرير منفصل")}
        </button>
      </div>
      {/* The original is always on the left, in both languages. */}
      <div className="panes" dir="ltr">
        {([0, 1] as const).map((side) => {
          const doc = docs[side];
          return (
            <section key={side} dir={arabic ? "rtl" : "ltr"}>
              <div className="paneHead">
                <span className="pill">{names[side][0]}</span>
                <strong dir="auto">{doc?.title}</strong>
                <div className="spacer" />
                {doc && side === 1 && (
                  <>
                    <button disabled={busy || !dirty} onClick={() => store()}>
                      <Save />
                      {t("Save", "حفظ")}
                    </button>
                    <button
                      disabled={busy}
                      onClick={() =>
                        perform(async () => {
                          await flush();
                          await onOpen(doc.id);
                        })
                      }
                    >
                      {t("Open with Assistant", "افتح مع المساعد")}
                      <ArrowRight />
                    </button>
                  </>
                )}
                {doc && (
                  <button
                    className="icon"
                    disabled={busy}
                    aria-label={t("Close this document", "إغلاق المستند")}
                    onClick={() =>
                      perform(async () => {
                        if (side === 1) await flush();
                        put(side);
                      })
                    }
                  >
                    <X />
                  </button>
                )}
              </div>
              {doc ? (
                <Editor
                  key={doc.id}
                  id={doc.id}
                  ref={panes[side]}
                  arabic={arabic}
                  reading={side === 0}
                  onDirty={(d) => side === 1 && setDirty(d)}
                  onReady={() => {}}
                  onSave={(data) => side === 1 && void store(data)}
                  sideBySide
                  onMove={() => void follow(side)}
                />
              ) : (
                <div className="paneEmpty">
                  <b>{side + 1}</b>
                  <h3>{names[side][1]}</h3>
                  <p>{names[side][2]}</p>
                  <button className="primary" disabled={busy} onClick={() => pick(side)}>
                    <FolderOpen />
                    {t("Choose a file", "اختر ملفاً")}
                  </button>
                  {recent.length > 0 && (
                    <div className="paneRecent">
                      <small>{t("or a recent document", "أو مستنداً حديثاً")}</small>
                      {recent.slice(0, 4).map((j) => (
                        <button key={j.id} disabled={busy} onClick={() => pick(side, j.id)}>
                          <FileText />
                          <span dir="auto">{j.title}</span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </section>
          );
        })}
      </div>
    </div>
  );
}
