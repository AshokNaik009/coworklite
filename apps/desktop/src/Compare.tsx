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
}: Props) {
  const t = (en: string, ar: string) => (arabic ? ar : en);
  const [docs, setDocs] = useState<[Doc?, Doc?]>([]);
  const [linked, setLinked] = useState(true);
  const [dirty, setDirty] = useState(false);
  const panes = [useRef<EditorHandle>(null), useRef<EditorHandle>(null)] as const;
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
        <Languages />
        <strong>{t("Translation mode", "وضع الترجمة")}</strong>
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
            "Unlink, line the pages up, then link again to keep them level",
            "افصل التمرير واضبط الصفحتين ثم اربطهما من جديد",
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
                  onScroll={(turn) => linked && panes[1 - side].current?.scroll(turn)}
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
                  {jobs.length > 0 && (
                    <div className="paneRecent">
                      <small>{t("or a recent document", "أو مستنداً حديثاً")}</small>
                      {jobs.slice(0, 4).map((j) => (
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
