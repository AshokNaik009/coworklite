import { ArrowRight, BookOpen, Download } from "lucide-react";

type Props = {
  local: boolean;
  arabic: boolean;
  settings: () => void;
  practice: () => void;
};

export function Guide({ local, arabic, settings, practice }: Props) {
  const t = (en: string, ar: string) => (arabic ? ar : en);
  return (
    <div className="scroll">
      <section className="library handbook">
        <div className="guideIntro">
          <small>
            <BookOpen />
            {t("GETTING STARTED", "دليل البدء")}
          </small>
          <h1>
            {t("Try a job before you download.", "جرّب مهمة قبل التنزيل.")}
          </h1>
          <p>
            {t(
              "Use a fictional lease to try edits, review a plan and undo a change. No model, API key or client file needed.",
              "استخدم عقداً تجريبياً للتعديل ومراجعة الخطة والتراجع. لا تحتاج إلى نموذج أو مفتاح أو ملف عميل.",
            )}
          </p>
          <button className="primary" onClick={practice}>
            {t("Try a sample lease", "جرّب عقداً نموذجياً")}
            <ArrowRight />
          </button>
        </div>
        <div className="guideColumns">
          <article>
            <h2>
              {t(
                "01 / Set up offline translation",
                "١ / إعداد الترجمة المحلية",
              )}
            </h2>
            <p className="runtime">
              {local
                ? t(
                    "This build can run the Reader.",
                    "يدعم الإصدار تشغيل القارئ.",
                  )
                : t(
                    "Downloads only. To run the Reader, launch the local build:",
                    "التنزيل فقط. لتشغيل القارئ استخدم:",
                  )}
            </p>
            {!local && (
              <code dir="ltr">
                npm --prefix apps/desktop run desktop -- --features local
              </code>
            )}
            <ol>
              <li>
                {t(
                  "Open Settings → Local models. Start with Reader (Gemma 4 E4B, 4.22 GB). You don’t need the other downloads for text translation.",
                  "افتح الإعدادات ← النماذج المحلية. ابدأ بالقارئ Gemma 4 E4B بحجم 4.22 غيغابايت. لا تحتاج إلى بقية النماذج لترجمة النصوص.",
                )}
              </li>
              <li>
                {t(
                  "Choose Download. If interrupted, click Resume. Offline? Use the folder icon to install the matching GGUF. Never rename a .part file.",
                  "اختر التنزيل ثم الاستئناف إذا انقطع. للتثبيت دون إنترنت اختر ملف GGUF المطابق عبر رمز المجلد. لا تغير اسم ملف .part.",
                )}
              </li>
              <li>
                {t(
                  "Click Verify. Downloaded means the size matches; Verified checks the file hash. Ready means the Reader loaded and passed its startup check, not that its translation is accurate.",
                  "اختر التحقق. اكتمال التنزيل يعني مطابقة الحجم والتحقق يعني مطابقة البصمة. الجاهزية تعني نجاح التشغيل لا دقة الترجمة.",
                )}
              </li>
            </ol>
            <button className="border" onClick={settings}>
              <Download />
              {t("Open model settings", "إعدادات النماذج")}
            </button>
            <details>
              <summary>
                {t("Do I need Vision or Doer?", "هل أحتاج إلى النماذج الأخرى؟")}
              </summary>
              <p>
                {t(
                  "Not yet. Vision is a companion for scans. Qwen 9B and 27B are intended for planning. You can download them, but neither OCR nor open-ended AI planning is connected in this build.",
                  "ليس الآن. نموذج الرؤية للمسح الضوئي ونماذج Qwen للتخطيط. يمكن تنزيلها، لكن استخراج النصوص والتخطيط غير متصلين بعد.",
                )}
              </p>
            </details>
          </article>
          <article>
            <h2>
              {t("02 / Give one clear instruction", "٢ / أدخل طلباً واضحاً")}
            </h2>
            <p>
              {t(
                "Create the sample Word draft. Name the exact text or field and its replacement. Try these one at a time:",
                "أنشئ مسودة وورد من المثال. حدد النص أو الحقل والقيمة البديلة. جرّب كل أمر على حدة:",
              )}
            </p>
            {[
              "Change the rent to AED 6,000",
              "Change the reference number from DXB to SSE",
              "Make all headings bold and 14 point",
            ].map((s) => (
              <code dir="ltr" key={s}>
                {s}
              </code>
            ))}
            <p>
              {t(
                "Check the affected paragraphs and number of matches before Run. Cancel a wrong plan, or use Undo last edit after saving.",
                "راجع الفقرات وعدد المطابقات قبل التنفيذ. ألغِ الخطة الخاطئة أو تراجع بعد الحفظ.",
              )}
            </p>
            <p>
              {t(
                "On Mac, choose EN or AR beside the microphone. Speak, stop, correct the transcript and press Send. An installed on-device speech language is required.",
                "على ماك اختر اللغة بجانب الميكروفون وتحدث ثم أوقف التسجيل وراجع النص قبل الإرسال. يجب توفر لغة التعرف المحلي.",
              )}
            </p>
            <h2>{t("03 / Translate and check", "٣ / ترجم وراجع")}</h2>
            <p>
              {t(
                "Use a template draft, not an imported file. Pick a relevant Skill, leave cloud off, then choose Translate to Arabic. In Review, compare names, amounts, dates and references against the source.",
                "استخدم مسودة قالب لا ملفاً مستورداً. اختر المهارة المناسبة وعطّل السحابة ثم اختر الترجمة إلى العربية. راجع الأسماء والمبالغ والتواريخ والمراجع مع المصدر.",
              )}
            </p>
            <p>
              {t(
                "Use WordCraft for layout, GridCraft for spreadsheets and DeckCraft for slides. Save, quit the editor, then review the new version. Only a sworn translator can approve delivery.",
                "استخدم WordCraft للتنسيق وGridCraft للجداول وDeckCraft للشرائح. احفظ وأغلق المحرر وراجع النسخة. يعتمد التسليم مترجم محلف فقط.",
              )}
            </p>
          </article>
        </div>
      </section>
    </div>
  );
}
