import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowLeft, Pencil, Save } from "lucide-react";
import "./editor.css";

type Props = {
  job: {
    id: string;
    revision: string;
    title: string;
    body: string;
    source: string;
  };
  arabic: boolean;
  onClose: () => void;
  onSave: (lines: string[]) => Promise<void>;
};

export function DocumentEditor({ job, arabic, onClose, onSave }: Props) {
  const [original, setOriginal] = useState<string[]>([]);
  const [lines, setLines] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [discard, setDiscard] = useState(false);
  const [error, setError] = useState("");
  const dirty = lines.some((line, i) => line !== original[i]);
  const source = job.body.split("\n");
  const t = (en: string, ar: string) => (arabic ? ar : en);
  useEffect(() => {
    let live = true;
    invoke<string[]>("manual_get", {
      data: { id: job.id, revision: job.revision },
    })
      .then((initial) => {
        if (live) {
          setOriginal(initial);
          setLines(initial);
        }
      })
      .catch((e) => {
        if (live) setError(String(e));
      });
    return () => {
      live = false;
    };
  }, [job.id, job.revision]);
  useEffect(() => {
    if (!dirty) return;
    const warn = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = true;
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty]);
  async function save() {
    if (!dirty || saving) return;
    setSaving(true);
    setError("");
    setDiscard(false);
    try {
      await onSave(lines);
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  }
  function close() {
    if (!saving) {
      if (dirty) setDiscard(true);
      else onClose();
    }
  }
  return (
    <section
      className="documentEditor"
      role="dialog"
      aria-modal="true"
      aria-label="Edit document"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
          e.preventDefault();
          void save();
        }
        if (e.key === "Escape") {
          if (discard) setDiscard(false);
          else close();
        }
      }}
    >
      <header>
        <button onClick={close} disabled={saving}>
          <ArrowLeft />
          {t("Back", "رجوع")}
        </button>
        <strong dir="auto">{job.title}</strong>
        <div className="spacer" />
        <span role="status">
          {dirty
            ? t("Unsaved changes", "تغييرات غير محفوظة")
            : t("Editing a copy", "تعديل نسخة")}
        </span>
        <button className="primary" disabled={!dirty || saving} onClick={save}>
          <Save />
          {saving
            ? t("Saving…", "جار الحفظ")
            : t("Save changes", "حفظ التغييرات")}
        </button>
      </header>
      {discard ? (
        <div className="editHint" role="alert">
          {t("Discard unsaved edits?", "تجاهل التغييرات؟")}
          <button onClick={() => setDiscard(false)}>
            {t("Keep editing", "متابعة التعديل")}
          </button>
          <button className="border" onClick={onClose}>
            {t("Discard", "تجاهل")}
          </button>
        </div>
      ) : (
        <div className="editHint">
          <Pencil />
          {t(
            "Click anywhere in the text to edit. Save creates a new Word version.",
            "اضغط على النص لتعديله. الحفظ ينشئ نسخة وورد جديدة.",
          )}
        </div>
      )}
      {error && (
        <div className="editHint" role="alert">
          {error}
        </div>
      )}
      <div className="editScroll">
        <div className="editPaper">
          {lines.map((line, index) => {
            const marker = source[index]?.slice(
              0,
              source[index].length - original[index].length,
            );
            return (
              <textarea
                key={index}
                dir="auto"
                rows={1}
                spellCheck={false}
                readOnly={saving}
                aria-label={`Paragraph ${index + 1}`}
                value={line}
                className={
                  marker === "# "
                    ? "docTitle"
                    : marker === "## "
                      ? "docHeading"
                      : ""
                }
                onChange={(e) => {
                  const next = lines.slice();
                  next[index] = e.target.value;
                  setLines(next);
                }}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing) return;
                  const field = e.currentTarget;
                  if (job.source && e.key === "Enter") {
                    e.preventDefault();
                    setError(
                      "Keep translated paragraphs aligned with the source.",
                    );
                    return;
                  }
                  const previous =
                    e.key === "ArrowUp" && field.selectionStart === 0;
                  const following =
                    e.key === "ArrowDown" && field.selectionEnd === line.length;
                  if (!previous && !following) return;
                  const sibling = previous
                    ? field.previousElementSibling
                    : field.nextElementSibling;
                  if (sibling instanceof HTMLTextAreaElement) {
                    e.preventDefault();
                    sibling.focus();
                    const pos = previous ? sibling.value.length : 0;
                    sibling.setSelectionRange(pos, pos);
                  }
                }}
              />
            );
          })}
        </div>
      </div>
    </section>
  );
}
