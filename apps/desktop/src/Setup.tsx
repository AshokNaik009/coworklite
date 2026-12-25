import { useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  Check,
  FileText,
  FolderOpen,
  KeyRound,
  LockKeyhole,
  Mic,
  Sparkles,
} from "lucide-react";

const folders = [
  ["Downloads", "التنزيلات"],
  ["Documents", "المستندات"],
  ["Desktop", "سطح المكتب"],
] as const;

type Props = {
  arabic: boolean;
  mark: ReactNode;
  /** The same list of local models as in Settings. */
  models: ReactNode;
  onOpen: () => void;
  onProviders: () => void;
  onDone: () => void;
};

/** What a new person sees first. Every step can be skipped. */
export function Setup({
  arabic,
  mark,
  models,
  onOpen,
  onProviders,
  onDone,
}: Props) {
  const [step, setStep] = useState(0);
  const [allowed, setAllowed] = useState<Record<string, boolean>>({});
  const t = (en: string, ar: string) => (arabic ? ar : en);
  const steps = [
    t("Welcome", "مرحباً"),
    t("Local models", "النماذج المحلية"),
    t("Your files", "ملفاتك"),
  ];
  // Reading the folder's list is what makes macOS ask. Nothing is kept.
  const allow = async (folder: string) => {
    const ok = await invoke<boolean>("folder_access", {
      data: { folder },
    }).catch(() => false);
    setAllowed((was) => ({ ...was, [folder]: ok }));
  };
  return (
    <div className="setup" role="dialog" aria-modal="true" aria-labelledby="setupTitle">
      <section>
        <ol className="setupSteps">
          {steps.map((name, i) => (
            <li key={name} aria-current={i === step ? "step" : undefined}>
              <span>{i < step ? <Check /> : i + 1}</span>
              {name}
            </li>
          ))}
        </ol>
        <div className="setupBody" key={step}>
          {step === 0 && (
            <>
              <div className="setupMark">{mark}</div>
              <h1 id="setupTitle">
                {t("Welcome to Cowork Lite", "مرحباً بك في Cowork Lite")}
              </h1>
              <p>
                {t(
                  "Edit Word, Excel and PowerPoint files with an assistant beside you.",
                  "حرر ملفات وورد وإكسل وباوربوينت مع مساعد بجانبك.",
                )}
              </p>
              <ul className="setupFacts">
                <li>
                  <LockKeyhole />
                  {t(
                    "Works on this computer. Your text goes elsewhere only if you add your own key and switch it on for a job.",
                    "يعمل على هذا الجهاز. لا يرسل نصك إلى الخارج إلا إذا أضفت مفتاحك وفعّلته لمهمة.",
                  )}
                </li>
                <li>
                  <Sparkles />
                  {t(
                    "Shows you a plan before it changes a document, and every edit can be undone.",
                    "يعرض خطة قبل تغيير المستند ويمكن التراجع عن كل تعديل.",
                  )}
                </li>
                <li>
                  <FileText />
                  {t(
                    "Works on a copy until you press Save, and keeps a backup beside your file.",
                    "يعمل على نسخة حتى تضغط حفظ ويحتفظ بنسخة احتياطية بجانب ملفك.",
                  )}
                </li>
              </ul>
            </>
          )}
          {step === 1 && (
            <>
              <h1 id="setupTitle">
                {t("Get the local models", "احصل على النماذج المحلية")}
              </h1>
              <p>
                {t(
                  "Download them once and they work offline. You can edit files by hand without them.",
                  "نزّلها مرة واحدة لتعمل دون اتصال. يمكنك التحرير يدوياً بدونها.",
                )}
              </p>
              {models}
              <button className="link" onClick={onProviders}>
                <KeyRound />
                {t(
                  "Use my own Claude, OpenAI or OpenRouter key instead",
                  "استخدم مفتاحي من Claude أو OpenAI أو OpenRouter",
                )}
              </button>
            </>
          )}
          {step === 2 && (
            <>
              <h1 id="setupTitle">{t("Choose your files", "اختر ملفاتك")}</h1>
              <p>
                {t(
                  "Cowork Lite opens only the files you pick. Save also writes a backup beside your file, so macOS may ask about the folder. You can allow it now.",
                  "يفتح Cowork Lite الملفات التي تختارها فقط. يكتب الحفظ نسخة احتياطية بجانب ملفك لذلك قد يسألك النظام عن المجلد. يمكنك السماح الآن.",
                )}
              </p>
              <ul className="setupFolders">
                {folders.map(([folder, ar]) => (
                  <li key={folder}>
                    <FolderOpen />
                    <strong>{t(folder, ar)}</strong>
                    {allowed[folder] === false && (
                      <small role="alert">
                        {t(
                          "Not allowed. Change it in System Settings → Privacy & Security → Files and Folders.",
                          "غير مسموح. غيّره من إعدادات النظام ← الخصوصية والأمان ← الملفات والمجلدات.",
                        )}
                      </small>
                    )}
                    {allowed[folder] ? (
                      <span className="setupOk" role="status">
                        <Check />
                        {t("Allowed", "مسموح")}
                      </span>
                    ) : (
                      <button className="border" onClick={() => allow(folder)}>
                        {t("Allow", "السماح")}
                      </button>
                    )}
                  </li>
                ))}
              </ul>
              <p>
                <Mic />{" "}
                {t(
                  "Dictation asks for the microphone the first time you use it.",
                  "يطلب الإملاء إذن الميكروفون عند أول استخدام.",
                )}
              </p>
            </>
          )}
        </div>
        <div className="actions">
          <button onClick={onDone}>{t("Skip setup", "تخطي الإعداد")}</button>
          <div className="spacer" />
          {step > 0 && (
            <button onClick={() => setStep(step - 1)}>{t("Back", "رجوع")}</button>
          )}
          {step < 2 ? (
            <button className="primary" onClick={() => setStep(step + 1)}>
              {step ? t("Continue", "متابعة") : t("Get started", "ابدأ")}
              <ArrowRight />
            </button>
          ) : (
            <button className="primary" onClick={onOpen}>
              {t("Open my first file", "افتح أول ملف")}
              <ArrowRight />
            </button>
          )}
        </div>
      </section>
    </div>
  );
}
