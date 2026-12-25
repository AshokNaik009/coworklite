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
                    "This build runs the assistant and translation on this computer.",
                    "يشغّل هذا الإصدار المساعد والترجمة على هذا الجهاز.",
                  )
                : t(
                    "This build only downloads models. To run them, start the standard build:",
                    "التنزيل فقط. لتشغيل القارئ استخدم:",
                  )}
            </p>
            {!local && (
              <code dir="ltr">
                npm --prefix apps/desktop run desktop
              </code>
            )}
            <ol>
              <li>
                {t(
                  "Open Settings → Local models. Get the Doer (Qwen3.5 9B) for the assistant and the Reader (Gemma 4 E4B, 4.22 GB) for translation.",
                  "افتح الإعدادات ← النماذج المحلية. نزّل Qwen3.5 9B للمساعد وGemma 4 E4B للترجمة.",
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
                  "Click Verify. Downloaded means the size matches; Verified checks the file hash. Ready means the model loaded and passed its startup check, not that its work is accurate.",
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
                {t("Do I need Vision or the 27B model?", "هل أحتاج إلى النماذج الأخرى؟")}
              </summary>
              <p>
                {t(
                  "No. Vision is a companion for scans and the 27B Doer is for larger computers. Neither is connected in this build.",
                  "لا. نموذج الرؤية للمسح الضوئي ونموذج 27B للأجهزة الأكبر، وكلاهما غير متصل بعد.",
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
                "Open a Word, Excel or PowerPoint file and ask in your own words. Try these on the sample draft:",
                "افتح ملف وورد أو إكسل أو باوربوينت واطلب ما تريد بكلماتك. جرّب على المسودة:",
              )}
            </p>
            {[
              "Change the rent to AED 6,000",
              "Add a clause after the rent about late payment",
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
                "To translate part of a file, select it and choose Translate in the Assistant. For a whole Word file, choose Translate to Arabic. Tables, pictures, headers and footers stay in place, and headers and footers are not translated. In Review, compare names, amounts, dates and references against the source.",
                "لترجمة جزء من الملف حدده واختر ترجمة في المساعد. ولترجمة ملف وورد كاملاً اختر Translate to Arabic. تبقى الجداول والصور والترويسة والتذييل في مكانها ولا تترجم الترويسة والتذييل. راجع الأسماء والمبالغ والتواريخ والمراجع مع المصدر.",
              )}
            </p>
            <p>
              {t(
                "Type straight into the document at any time. Save writes to your own file and first keeps a backup beside it. Set your office letterhead in Templates to use its header, footer and logo in new drafts. Only a sworn translator can approve delivery.",
                "يمكنك الكتابة في المستند مباشرة. يحفظ زر الحفظ في ملفك بعد الاحتفاظ بنسخة احتياطية بجانبه. عيّن ترويسة مكتبك من القوالب لاستخدامها في المسودات الجديدة. يعتمد التسليم مترجم محلف فقط.",
              )}
            </p>
          </article>
        </div>
      </section>
    </div>
  );
}
