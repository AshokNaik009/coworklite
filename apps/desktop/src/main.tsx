import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Channel, invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  ArrowUp,
  BookOpen,
  Check,
  ChevronDown,
  ChevronRight,
  Cloud,
  Copy,
  Download,
  FilePlus2,
  FileText,
  FolderOpen,
  Globe2,
  KeyRound,
  Languages,
  Layers3,
  LayoutTemplate,
  LockKeyhole,
  Mic,
  Trash2,
  RotateCcw,
  Save,
  Square,
  Monitor,
  Moon,
  Sun,
  PanelLeft,
  Plus,
  Search,
  Settings2,
  ShieldCheck,
  Sparkles,
  TextSelect,
  ExternalLink,
  Undo2,
  Upload,
  X,
} from "lucide-react";
import "@fontsource-variable/inter";
import "@fontsource-variable/space-grotesk";
import "@fontsource/space-mono/latin-400.css";
import "@fontsource-variable/noto-sans-arabic";
import "./style.css";
import "./theme.css";
import { keepAwake } from "./awake";
import { Compare } from "./Compare";
import { Editor, type EditorHandle } from "./Editor";
import { editorFor, extensionOf, type Selection } from "./office";
import { Guide } from "./Guide";
import { Setup } from "./Setup";
import { usePreferences } from "./preferences";
import { fieldNames, fillPreview, skillFiles } from "./fields";

type Template = {
  id: string;
  title: string;
  description: string;
  fields: string[];
  body: string;
};
type Skill = {
  id: string;
  title: string;
  version: number;
  prompt: string;
  checks: string[];
  temperature: number;
  max_output_tokens: number;
  task?: string;
};
type Job = {
  id: string;
  title: string;
  client: string;
  document: string;
  body: string;
  revision: string;
  previous: string | null;
  messages: { role: string; text: string }[];
  skill: string;
  model: string;
  cloud: boolean;
  provider: string;
  source: string;
  status: string;
  origin: string | null;
  saved: string | null;
  findings?: {
    rule: string;
    expected?: string;
    found?: string;
    paragraph: number;
  }[];
};
type Workspace = {
  templates: Template[];
  skills: Skill[];
  jobs: Job[];
  providers: Provider[];
  local: boolean;
  letterhead: boolean;
};
type Provider = { id: string; name: string; local: boolean };
type Panel = "templates" | "skills" | "jobs" | "editor" | "guide" | "compare";
type Modal =
  | "create"
  | "use"
  | "import"
  | "upload"
  | "skill"
  | "settings"
  | "export"
  | "";
const call = <T,>(cmd: string, data: object = {}) => invoke<T>(cmd, { data });
const label = (key: string) =>
  key.replaceAll("_", " ").replace(/^./, (c) => c.toUpperCase());
const example: Record<string, string> = {
  reference: "DXB-2026-014",
  landlord: "Sample Properties LLC",
  tenant: "Example Tenant",
  property: "Unit 14, Marina Walk, Dubai",
  monthly_rent: "5,000",
  start_date: "1 January 2027",
  end_date: "31 December 2027",
};

function Mark() {
  return (
    <svg viewBox="0 0 40 40" width="34" height="34" aria-hidden>
      <rect width="40" height="40" rx="11" fill="#175949" />
      <path fill="#FEF9EA" d="M7 13l12 4v16L7 29z" />
      <path fill="#98DBC9" d="M33 13l-12 4v16l12-4z" />
      <path fill="#F6C17A" d="M9 10l11-4 11 4-11 4z" />
    </svg>
  );
}
function Skyline() {
  return (
    <svg className="sky" viewBox="0 0 480 184" fill="none" aria-hidden>
      <circle cx="320" cy="118" r="92" fill="#efc485" />
      <g stroke="#a1cabe" strokeWidth=".7" opacity=".65">
        {[0, 1, 2, 3, 4, 5, 6].map((i) => (
          <circle key={i} cx="320" cy="118" r={105 + i * 11} />
        ))}
      </g>
      <path
        fill="#78ac99"
        d="M25 184v-23h54v-38l9-9 9 9v25h19v-41h10V91h12v50h42v-17h24V99h10v-6h9v37h29v-24h12v10h32v-7h24V92h11v-9h12v51h20V94l10-19 10 19v18h12V99h17v18h30V92h12v92Z"
      />
      <path
        fill="#367965"
        d="M0 184v-13h47v-29h12v9h34v-18h11v-8h10v30h23v-19h7v-21l13-12 14 13v24h37v-15h19v31h12v-18h58v-12h37v-19h18v41h46v-27h16V77l6-12 8 12v55h22V98h13v-9h17v95Z"
      />
      <path
        fill="#113E37"
        d="M99 184v-17h56v-13h20v-38h8V77l9-12 8 12v54h7v25h28v-13h31v-16h7v-19h6V87h5V66h5V46h4V30h3V5h2v39h4v25h5v24h6v27h8v28h8v13h14v-28h9v-18l9-12 8 12v23h13v-16h9v37h19v-22h16v-19h11v47h43v19Z"
      />
      <g stroke="#93c6b4" strokeWidth="1.2">
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <path
            key={i}
            d={`M${279 + i * 6} 153v-${43 + Math.min(i, 5 - i) * 21} M${184 + i * 3} 138v-49`}
          />
        ))}
      </g>
      <path
        d="M49 71l9 4 9-5m15-9 8 4 8-6m61-23 6 3 6-4"
        stroke="#c7e1d7"
        strokeWidth="1.7"
      />
    </svg>
  );
}
function Paper({ index }: { index: number }) {
  return (
    <div className={"paperArt color" + (index % 3)}>
      <div className="mini">
        <span />
        <i />
        <i />
        <b />
        {Array.from({ length: 5 }, (_, i) => (
          <i key={i} />
        ))}
        <b />
        <i />
        <i />
      </div>
      <span className="stamp">
        <FileText size={16} /> DOCX
      </span>
    </div>
  );
}

function App() {
  const [ws, setWs] = useState<Workspace>({
    templates: [],
    skills: [],
    jobs: [],
    providers: [],
    local: false,
    letterhead: false,
  });
  const [loadedJobs, setLoadedJobs] = useState(false);
  const [panel, setPanel] = useState<Panel>("templates");
  const [blank, setBlank] = useState("");
  const [trash, setTrash] = useState<Job[]>();
  const [deleting, setDeleting] = useState<Job>();
  const jobs = trash ?? ws.jobs;
  // The editor keeps its own state. A new number loads the stored file afresh.
  const [loaded, setLoaded] = useState(0);
  const [ready, setReady] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [progress, setProgress] = useState("");
  const [losses, setLosses] = useState<{ list: string[]; as: boolean }>();
  const editor = useRef<EditorHandle>(null);
  const [listening, setListening] = useState(false);
  const [speechArabic, setSpeechArabic] = useState(false);
  const [modal, setModal] = useState<Modal>("");
  const [arabic, setArabic] = useState(false);
  const [busy, setBusy] = useState(false),
    [error, setError] = useState(""),
    [notice, setNotice] = useState("");
  const [search, setSearch] = useState(""),
    [collapsed, setCollapsed] = useState(() => window.innerWidth <= 700);
  const [selected, setSelected] = useState<Template>(),
    [skill, setSkill] = useState<Skill>(),
    [job, setJob] = useState<Job>();
  const [draft, setDraft] = useState(""),
    [title, setTitle] = useState(""),
    [client, setClient] = useState(""),
    [desc, setDesc] = useState("");
  const [values, setValues] = useState<Record<string, string>>({}),
    [files, setFiles] = useState<Record<string, string>>({});
  const [key, setKey] = useState(""),
    [hint, setHint] = useState(""),
    [cloud, setCloud] = useState(false),
    [model, setModel] = useState(""),
    [skillId, setSkillId] = useState("");
  const [prompt, setPrompt] = useState(""),
    [plan, setPlan] = useState(""),
    [asked, setAsked] = useState("");
  const [review, setReview] = useState(false);
  // The document comes first; the Assistant slides in when it is wanted.
  const [assistant, setAssistant] = useState(false);
  const [selection, setSelection] = useState<Selection>();
  const [using, setUsing] = useState<Skill>();
  const [picking, setPicking] = useState(false);
  const [providerId, setProviderId] = useState("");
  const [names, setNames] = useState<string[]>([]);
  const compare = useRef<{ flush(): Promise<void> }>(null);
  const wide = useRef(false);
  const input = useRef<HTMLInputElement>(null),
    chat = useRef<HTMLDivElement>(null);
  const t = (en: string, ar: string) => (arabic ? ar : en);
  const current = panel === "editor" ? job : undefined;
  const extension = extensionOf(current?.document ?? "") ?? "docx";
  const editorName = editorFor(`.${extension}`)?.name;
  const word = extension === "docx";
  const provider = ws.providers.find(
    // Jobs from before the choice of provider used OpenAI.
    (p) => p.id === (current?.provider || "openai"),
  );
  const chosen = ws.providers.find((p) => p.id === providerId);
  const attached = selection && !selection.offer ? selection : undefined;
  const taskName = (s: Skill) =>
    s.task === "rewrite"
      ? t("Rewrite", "إعادة صياغة")
      : s.task === "check"
        ? t("Check", "فحص")
        : t("Translate", "ترجمة");
  // New people start with setup. Anyone with jobs has been here before.
  const [welcomed, setWelcomed] = useState(
    () => localStorage.getItem("welcomed") === "yes",
  );
  const setup = loadedJobs && !welcomed && !ws.jobs.length;
  const welcome = () => {
    localStorage.setItem("welcomed", "yes");
    setWelcomed(true);
  };
  const unsaved = !!current && (dirty || current.saved !== current.revision);
  const preferences = usePreferences(modal === "settings" || setup, ws.local);
  const visible = (text: string) =>
    text.toLowerCase().includes(search.toLowerCase());
  const thinking = busy && !!asked;
  const reload = async () => {
    setWs(await call<Workspace>("job_list"));
    setLoadedJobs(true);
  };
  const perform = async (fn: () => Promise<void>) => {
    setError("");
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      if (String(e) !== "Cancelled")
        setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    void perform(reload);
  }, []);
  useEffect(() => {
    document.documentElement.dir = arabic ? "rtl" : "ltr";
    document.documentElement.lang = arabic ? "ar" : "en";
  }, [arabic]);
  useEffect(() => {
    if (notice) {
      const timer = setTimeout(() => setNotice(""), 3800);
      return () => clearTimeout(timer);
    }
  }, [notice]);
  useEffect(() => {
    chat.current?.scrollTo(0, chat.current.scrollHeight);
  }, [plan, job, asked]);
  /** Keep work typed in the editor as a version, without reloading it. */
  const flush = async (known?: string): Promise<Job | undefined> => {
    if (!current) return undefined;
    if (!known && (!dirty || !ready || !editor.current)) return current;
    const data = known ?? (await editor.current!.save());
    const updated = await call<Job>("document_sync", {
      id: current.id,
      revision: current.revision,
      data,
    });
    setDirty(false);
    setJob(updated);
    return updated;
  };
  /** Load the stored file again after it changed outside the editor. */
  const show = (j: Job) => {
    setJob(j);
    setReady(false);
    setDirty(false);
    setLoaded((n) => n + 1);
  };
  const keep = async () => {
    if (panel === "compare") await compare.current?.flush();
    else await flush();
  };
  const bridge = useRef({ keep });
  bridge.current = { keep };
  // Load the model and let it read the file while the person is still typing.
  useEffect(() => {
    if (assistant && ready && current && !current.cloud && ws.local)
      void call("chat_warm", { id: current.id, live: true }).catch(() => {});
  }, [assistant, ready, current?.id, current?.revision]);
  useEffect(() => {
    type Request = {
      closing?: boolean;
      id: number;
      method: string;
      params: { done?: number; total?: number };
    };
    const page = new Channel<Request>();
    page.onmessage = async ({ closing, id, method, params }) => {
      if (closing) {
        try {
          await bridge.current.keep();
          await invoke("app_close");
        } catch (e) {
          setError(`${e}. Your last edits are not kept. Close again to quit.`);
        }
        return;
      }
      let reply;
      try {
        if (method === "cowork.progress") {
          setProgress(`${params.done} / ${params.total}`);
          reply = { value: null };
        } else if (!editor.current) throw new Error("The editor is not open.");
        else if (method === "cowork.save")
          reply = { value: await editor.current.save() };
        else reply = { value: await editor.current.request(method, params) };
      } catch (e) {
        reply = { error: e instanceof Error ? e.message : String(e) };
      }
      await invoke("editor_reply", { id, reply });
    };
    void invoke("editor_connect", { page }).catch((e) => setError(String(e)));
  }, []);
  const close = () => {
    setModal("");
    setError("");
    setKey("");
    setFiles({});
  };
  const leave = (next: Panel) =>
    dirty || panel === "compare"
      ? perform(async () => {
          await keep();
          navigate(next);
          await reload();
        })
      : navigate(next);
  const navigate = (next: Panel) => {
    setTrash(undefined);
    setPanel(next);
    setSearch("");
    setError("");
    setPlan("");
    setAsked("");
    setPrompt("");
    setSelection(undefined);
    setUsing(undefined);
    setPicking(false);
    setAssistant(false);
    if (next === "compare") {
      wide.current = collapsed;
      setCollapsed(true);
    } else if (panel === "compare") setCollapsed(wide.current);
  };
  const open = (j: Job) => {
    show(j);
    setReview(false);
    navigate("editor");
    close();
  };
  const saved = async (j: Job) => {
    open(j);
    await reload();
  };
  const moveJob = (target: Job, restore = false) =>
    perform(async () => {
      await call(restore ? "job_restore" : "job_delete", {
        id: target.id,
        revision: target.revision,
      });
      setDeleting(undefined);
      if (restore) setTrash(await call<Job[]>("job_trash"));
      if (!restore && job?.id === target.id) setJob(undefined);
      await reload();
      setNotice(
        restore
          ? t("Job restored", "تمت استعادة المهمة")
          : t("Job moved to Trash", "تم نقل المهمة إلى المهملات"),
      );
    });
  const start = (tpl: Template) => {
    setSelected(tpl);
    setValues({});
    setTitle(tpl.title);
    setClient("");
    setModal("use");
  };
  const create = (tpl?: Template) => {
    setTitle(tpl ? tpl.title + " copy" : "");
    setDraft(tpl?.body || "");
    setDesc(tpl?.description || "");
    setModal("create");
  };
  const upload = () =>
    perform(async () => saved(await call<Job>("document_add")));
  const newOfficeFile = (format: "xlsx" | "pptx") => {
    setBlank(format);
    setTitle(format === "xlsx" ? "New workbook" : "New presentation");
    setClient("");
    setModal("upload");
  };
  const settings = () => {
    setKey("");
    setCloud(current?.cloud || false);
    setModel(current?.model || "");
    setSkillId(current?.skill || "");
    setModal("settings");
    pickProvider(
      current?.cloud ? current.provider || "openai" : ws.providers[0]?.id,
    );
  };
  const pickProvider = (id: string) => {
    setProviderId(id);
    setNames([]);
    setKey("");
    setHint("");
    void perform(async () =>
      setHint(
        (await call<{ hint: string }>("model_status", { provider: id })).hint ||
          "",
      ),
    );
  };
  const send = (text: string, skill = using, translate = false) =>
    perform(async () => {
      if (!current || (!text.trim() && !skill && !translate)) return;
      const about = attached;
      setAsked([skill && `/${skill.title}`, text].filter(Boolean).join("\n"));
      setPrompt("");
      setPicking(false);
      try {
        await flush();
        const r = await call<{ plan?: string; small?: boolean; job?: Job }>(
          "chat_send",
          {
            id: current.id,
            text,
            selection: about?.raw ?? null,
            skill: translate ? "translate" : skill?.id,
            live: ready,
          },
        );
        setUsing(undefined);
        // Formatting only what the person selected needs no second click.
        if (r.plan && r.small) {
          await carryOut(true);
          if (about)
            await editor.current?.select(about.raw).catch(() => undefined);
        } else if (r.plan) setPlan(r.plan);
        else {
          setAsked("");
          setJob(r.job);
        }
      } catch (e) {
        setAsked("");
        setPrompt(text);
        throw e;
      }
    });
  const store = async (as: boolean, allow = false, known?: string) => {
    const latest = await flush(known);
    if (!latest) return;
    const r = await call<{ job?: Job; losses?: string[]; backup?: string }>(
      "job_save",
      {
        id: latest.id,
        as: as || !latest.origin,
        name: latest.origin ? latest.document : `${latest.title}.${extension}`,
        allow,
      },
    );
    if (r.losses) {
      setLosses({ list: r.losses, as });
      return;
    }
    setLosses(undefined);
    setJob(r.job);
    setNotice(
      r.backup
        ? t(`Saved. Backup: ${r.backup}`, `تم الحفظ. النسخة السابقة: ${r.backup}`)
        : t("Saved", "تم الحفظ"),
    );
    await reload();
  };
  const saveRef = useRef(store);
  saveRef.current = store;
  const canSave = !!current && !busy && !plan && !modal && !losses;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (canSave) void perform(() => saveRef.current(e.shiftKey));
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [canSave]);
  const undo = () =>
    perform(async () => {
      const latest = await flush();
      const j = await call<Job>("run_undo", { id: latest?.id });
      setSelection(undefined);
      if (ready && (await editor.current?.reload().catch(() => false))) {
        setJob(j);
        setDirty(false);
      } else show(j);
      await reload();
      setNotice(t("Previous version restored", "تمت استعادة النسخة السابقة"));
    });
  const dictate = async () => {
    if (listening) {
      try {
        await call("voice_stop");
      } catch (e) {
        setError(String(e));
      }
      return;
    }
    setError("");
    setListening(true);
    try {
      const transcript = await call<string>("voice_start", {
        arabic: speechArabic,
      });
      setPrompt((old) =>
        [old.trimEnd(), transcript.trim()].filter(Boolean).join(" "),
      );
    } catch (e) {
      if (String(e) !== "Cancelled") setError(String(e));
    } finally {
      setListening(false);
    }
  };
  const carryOut = async (allow: boolean) => {
    setPlan("");
    if (!allow) setAsked("");
    const live = ready;
    try {
      const j = await call<Job>("chat_decide", {
        id: current?.id,
        allow,
        live,
      });
      if (!allow) return;
      // The open editor already holds the result it was watched making.
      if (live) {
        setJob(j);
        setDirty(false);
      } else show(j);
      await reload();
      setNotice(t("Done. Undo is available.", "تم. يمكنك التراجع."));
    } catch (e) {
      // Drop a half-finished edit and show the last good version.
      show(await call<Job>("job_get", { id: current?.id }));
      setSelection(undefined);
      throw e;
    } finally {
      setAsked("");
      setProgress("");
    }
  };
  const decide = (allow: boolean) =>
    perform(async () => {
      await carryOut(allow);
      // The words changed, so the old marks no longer mean anything.
      if (allow) setSelection(undefined);
    });
  const tabs: [Panel, typeof FileText, string][] = [
    ["jobs", FolderOpen, t("Jobs", "المهام")],
    ["templates", LayoutTemplate, t("Templates", "القوالب")],
    ["skills", Layers3, t("Skills", "المهارات")],
    ["guide", BookOpen, t("Guide", "الدليل")],
  ];
  const empty = (
    <div className="empty">
      {t("No matches. Try another search.", "لا توجد نتائج.")}
    </div>
  );
  const heading =
    panel === "templates"
      ? t("Document templates", "قوالب المستندات")
      : panel === "skills"
        ? t("Skills", "المهارات")
        : trash
          ? t("Trash", "المهملات")
          : t("All jobs", "جميع المهام");
  const titleInput = (
    <>
      <label>
        {t("Job title", "اسم المهمة")}
        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="Marina lease · December"
          required
          maxLength={100}
        />
      </label>
      <label>
        {t("Client", "العميل")}
        <input
          value={client}
          onChange={(e) => setClient(e.target.value)}
          placeholder={t("Optional", "اختياري")}
        />
      </label>
    </>
  );
  return (
    <div className={"app " + (collapsed ? "collapsed" : "")}>
      {setup && !modal && (
        <Setup
          arabic={arabic}
          mark={<Mark />}
          models={preferences.essentials}
          onProviders={settings}
          onOpen={() =>
            perform(async () => {
              await saved(await call<Job>("document_add"));
              welcome();
            })
          }
          onDone={welcome}
        />
      )}
      <aside inert={busy || listening || !!deleting || setup}>
        <div className="brand">
          <Mark />
          Cowork <em>Lite</em>
        </div>
        <button className="primary new" onClick={() => leave("templates")}>
          <Plus />
          {t("New job", "مهمة جديدة")}
        </button>
        <nav>
          {tabs.map(([k, Icon, text]) => (
            <button
              key={k}
              className={panel === k ? "active" : ""}
              onClick={() => leave(k)}
            >
              <Icon />
              {text}
            </button>
          ))}
        </nav>
        <div className="recent">{t("Recent jobs", "المهام الأخيرة")}</div>
        <div className="recents">
          {ws.jobs.slice(0, 8).map((j) => (
            <button
              key={j.id}
              className={current?.id === j.id ? "active" : ""}
              onClick={() =>
                perform(async () => {
                  if (current?.id === j.id) return;
                  await keep();
                  open(await call<Job>("job_get", { id: j.id }));
                })
              }
            >
              <FileText />
              <span dir="auto">{j.title}</span>
            </button>
          ))}
          {!ws.jobs.length && (
            <p>{t("Your drafts will appear here.", "ستظهر مسوداتك هنا.")}</p>
          )}
        </div>
        <div className="sideBottom">
          <button onClick={preferences.toggle}>
            {preferences.dark ? <Sun /> : <Moon />}
            {preferences.dark
              ? t("Light mode", "الوضع الفاتح")
              : t("Dark mode", "الوضع الداكن")}
          </button>
          <button onClick={() => setArabic(!arabic)}>
            <Globe2 />
            {t("العربية", "English")}
          </button>
          <button onClick={settings}>
            <Settings2 />
            {t("Settings", "الإعدادات")}
          </button>
        </div>
      </aside>
      <main inert={!!deleting || setup}>
        <header inert={listening}>
          <button
            aria-label="Toggle sidebar"
            className="icon"
            onClick={() => setCollapsed(!collapsed)}
          >
            <PanelLeft />
          </button>
          <span className="divider" />
          <span>{t("Workspace", "مساحة العمل")}</span>
          <ChevronRight />
          <strong dir="auto">
            {current?.title ||
              (panel === "compare"
                ? t("Translation mode", "وضع الترجمة")
                : tabs.find(([p]) => p === panel)?.[2])}
          </strong>
          <div className="spacer" />
          <span className={"privacy " + (current?.cloud ? "cloud" : "")}>
            {current?.cloud ? <Cloud /> : <Monitor />}
            {current?.cloud
              ? provider?.local
                ? t(
                    `${provider.name} on this computer`,
                    `${provider.name} على هذا الجهاز`,
                  )
                : t(
                    `Sending to ${provider?.name}`,
                    `الإرسال إلى ${provider?.name}`,
                  )
              : t("On this computer", "على هذا الجهاز")}
          </span>
          {current ? (
            <>
              <span className="saveState" role="status">
                {unsaved
                  ? t("Not saved to your file", "غير محفوظ في ملفك")
                  : t("Saved", "محفوظ")}
              </span>
              <button
                className="primary"
                disabled={!canSave || !unsaved}
                title={current.origin ?? undefined}
                onClick={() => perform(() => store(false))}
              >
                <Save />
                {t("Save", "حفظ")}
              </button>
              <button
                className="border"
                disabled={!canSave}
                onClick={() => perform(() => store(true))}
              >
                {t("Save as", "حفظ باسم")}
              </button>
              <button
                className="border"
                disabled={busy || !!plan}
                onClick={() =>
                  perform(async () => {
                    await flush();
                    setModal("export");
                  })
                }
              >
                <Download />
                {t("Export", "تصدير")}
              </button>
            </>
          ) : (
            <button className="border" disabled={busy} onClick={upload}>
              <Upload />
              {t("Open Office file", "فتح ملف أوفيس")}
            </button>
          )}
        </header>
        {panel === "guide" ? (
          <Guide
            local={ws.local}
            settings={settings}
            arabic={arabic}
            practice={() => {
              const lease = ws.templates.find((t) => t.id === "lease");
              if (lease) {
                start(lease);
                setTitle("Practice lease");
                setValues(example);
              } else navigate("templates");
            }}
          />
        ) : panel === "compare" ? (
          <Compare
            ref={compare}
            original={job}
            onBack={() =>
              perform(async () => {
                await keep();
                await reload();
                if (job) open(await call<Job>("job_get", { id: job.id }));
                else navigate("jobs");
              })
            }
            arabic={arabic}
            jobs={ws.jobs}
            busy={busy}
            perform={perform}
            onChanged={reload}
            onNotice={setNotice}
            onOpen={async (id) => open(await call<Job>("job_get", { id }))}
          />
        ) : !current ? (
          <div className="scroll">
            <section className="library">
              {panel === "templates" && (
                <div className="hero">
                  <Skyline />
                  <div>
                    <small>
                      {t(
                        "Word, Excel and PowerPoint",
                        "وورد وإكسل وباوربوينت",
                      )}
                    </small>
                    <h1>
                      {t("Start with a template.", "ابدأ باستخدام قالب.")}
                    </h1>
                    <p>
                      {t(
                        "Fill in the details once. Create a new Word draft every time.",
                        "أدخل التفاصيل مرة واحدة وأنشئ مسودة وورد جديدة.",
                      )}
                    </p>
                  </div>
                </div>
              )}
              {panel === "templates" && (
                <div className="officeStart">
                  <button disabled={busy} onClick={upload}>
                    <FolderOpen />
                    Open DOCX, XLSX or PPTX
                  </button>
                  <button onClick={() => newOfficeFile("xlsx")}>
                    <Plus />
                    Spreadsheet
                  </button>
                  <button onClick={() => newOfficeFile("pptx")}>
                    <Plus />
                    Presentation
                  </button>
                  <button
                    disabled={busy}
                    title={t(
                      "New Word drafts start from this file's header, footer and logo",
                      "تبدأ مسودات وورد الجديدة بترويسة هذا الملف وتذييله وشعاره",
                    )}
                    onClick={() =>
                      perform(async () => {
                        await call(
                          ws.letterhead ? "letterhead_clear" : "letterhead_set",
                        );
                        await reload();
                        setNotice(
                          ws.letterhead
                            ? t(
                                "Letterhead removed. Existing drafts keep theirs.",
                                "أزيلت الترويسة. تحتفظ المسودات الحالية بترويستها.",
                              )
                            : t(
                                "Letterhead set. New Word drafts will use it.",
                                "تم تعيين الترويسة للمسودات الجديدة.",
                              ),
                        );
                      })
                    }
                  >
                    {ws.letterhead ? <X /> : <FileText />}
                    {ws.letterhead
                      ? t("Remove letterhead", "إزالة ترويسة المكتب")
                      : t("Set office letterhead", "تعيين ترويسة المكتب")}
                  </button>
                </div>
              )}
              <div className="row sectionHead">
                <h2>{heading}</h2>
                <span className="count">
                  {panel === "templates"
                    ? ws.templates.length
                    : panel === "skills"
                      ? ws.skills.length
                      : jobs.length}
                </span>
                <div className="spacer" />
                {panel === "jobs" && (
                  <button
                    className="border"
                    disabled={busy}
                    onClick={() => {
                      setSearch("");
                      if (trash) setTrash(undefined);
                      else
                        void perform(async () =>
                          setTrash(await call<Job[]>("job_trash")),
                        );
                    }}
                  >
                    {trash ? <FolderOpen /> : <Trash2 />}
                    {trash
                      ? t("All jobs", "جميع المهام")
                      : t("Trash", "المهملات")}
                  </button>
                )}
                <div className="search">
                  <Search />
                  <input
                    aria-label="Search"
                    placeholder={t("Search", "بحث")}
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                  />
                </div>
                <button
                  className="primary"
                  onClick={() =>
                    panel === "skills"
                      ? setModal("import")
                      : panel === "templates"
                        ? create()
                        : navigate("templates")
                  }
                >
                  <Plus />
                  {panel === "skills"
                    ? t("Import skill", "استيراد مهارة")
                    : panel === "templates"
                      ? t("New template", "قالب جديد")
                      : t("New job", "مهمة جديدة")}
                </button>
              </div>
              {panel === "templates" && (
                <>
                  <div className="cards">
                    {ws.templates
                      .filter((x) => visible(x.title + " " + x.description))
                      .map((x, i) => (
                        <article key={x.id}>
                          <button className="cardTop" onClick={() => start(x)}>
                            <Paper
                              index={
                                x.id === "lease"
                                  ? 0
                                  : x.id === "authority"
                                    ? 1
                                    : x.id === "invoice"
                                      ? 2
                                      : i
                              }
                            />
                            <div className="cardBody">
                              <h3 dir="auto">{x.title}</h3>
                              <p dir="auto">
                                {x.description ||
                                  t("Custom office template", "قالب مخصص")}
                              </p>
                            </div>
                          </button>
                          <div className="row cardFoot">
                            <span>
                              {x.fields.length} {t("fields", "حقول")}
                            </span>
                            <button
                              className="icon"
                              aria-label={"Duplicate " + x.title}
                              title="Duplicate template"
                              onClick={() => create(x)}
                            >
                              <Copy />
                            </button>
                            <div className="spacer" />
                            <button className="link" onClick={() => start(x)}>
                              {t("Use template", "استخدام القالب")}
                              <ArrowRight />
                            </button>
                          </div>
                        </article>
                      ))}
                  </div>
                  {!ws.templates.some((x) =>
                    visible(x.title + " " + x.description),
                  ) && empty}
                  <div className="hint">
                    <ShieldCheck />
                    <span>
                      {t(
                        "Templates stay on this computer. New jobs never change your master copy.",
                        "تبقى القوالب على هذا الجهاز ولا تتغير النسخة الأصلية.",
                      )}
                    </span>
                  </div>
                </>
              )}
              {panel === "jobs" && (
                <>
                  {jobs
                    .filter((j) => visible(j.title + " " + j.client))
                    .map((j) => (
                      <div className="jobEntry" key={j.id}>
                        <button
                          className="listItem"
                          disabled={!!trash || busy}
                          onClick={() => open(j)}
                        >
                          <span className="tile">
                            <FileText />
                          </span>
                          <div>
                            <h3>{j.title}</h3>
                            <p>{j.client || j.document}</p>
                          </div>
                          <div className="spacer" />
                          <span className="pill">
                            {j.status === "review" ? "Review" : "Draft"}
                          </span>
                          {!trash && <ChevronRight />}
                        </button>
                        {trash ? (
                          <button
                            className="border"
                            disabled={busy}
                            onClick={() => moveJob(j, true)}
                          >
                            <RotateCcw />
                            {t("Restore", "استعادة")}
                          </button>
                        ) : (
                          <button
                            className="deleteJob"
                            disabled={busy}
                            title={t("Delete job", "حذف المهمة")}
                            aria-label={`${t("Delete job", "حذف المهمة")}: ${j.title}`}
                            onClick={() => setDeleting(j)}
                          >
                            <Trash2 />
                            {t("Delete", "حذف")}
                          </button>
                        )}
                      </div>
                    ))}
                  {trash && !jobs.length ? (
                    <div className="empty">
                      {t("Trash is empty", "المهملات فارغة")}
                    </div>
                  ) : !jobs.length ? (
                    <div className="empty">
                      <FolderOpen />
                      <h3>{t("No jobs yet", "لا توجد مهام")}</h3>
                      <p>
                        {t(
                          "Choose a template or open an Office file to begin.",
                          "اختر قالباً أو افتح ملف وورد.",
                        )}
                      </p>
                    </div>
                  ) : (
                    !jobs.some((j) => visible(j.title + " " + j.client)) &&
                    empty
                  )}
                </>
              )}
              {panel === "skills" && (
                <>
                  <p>
                    {t(
                      "A skill is a brief you write once and reuse. Open a document, then type / in the Assistant to rewrite, check or translate with one.",
                      "المهارة تعليمات تكتبها مرة وتستخدمها دائماً. افتح مستنداً واكتب / في المساعد لإعادة الصياغة أو الفحص أو الترجمة.",
                    )}
                  </p>
                  {ws.skills
                    .filter((s) => visible(s.title))
                    .map((s) => (
                      <button
                        className="listItem"
                        key={s.id}
                        onClick={() => {
                          setFiles({});
                          setSkill(s);
                          setModal("skill");
                        }}
                      >
                        <span className="tile">
                          <Layers3 />
                        </span>
                        <div>
                          <h3>{s.title}</h3>
                          <p>
                            {s.id} · v{s.version}
                          </p>
                        </div>
                        <div className="spacer" />
                        <span className="pill">{taskName(s)}</span>
                        <ChevronRight />
                      </button>
                    ))}
                  {!ws.skills.some((s) => visible(s.title)) && empty}
                  <div className="guide">
                    <BookOpen />
                    <div>
                      <h3>
                        {t("Write a better skill", "تحسين تعليمات الترجمة")}
                      </h3>
                      <p>
                        {t(
                          "Describe one task. Include {{source}}, state what must stay unchanged, and test on a synthetic clause before using client files.",
                          "حدّد مهمة واحدة واذكر ما يجب الحفاظ عليه ثم اختبر المهارة ببيانات وهمية.",
                        )}
                      </p>
                    </div>
                  </div>
                </>
              )}
            </section>
          </div>
        ) : (
          <div className="workspace">
            <section className="viewer" inert={listening}>
              <div className="toolbar">
                <button
                  className={!review ? "chosen" : ""}
                  onClick={() => setReview(false)}
                >
                  {editorName}
                </button>
                <button
                  className={review ? "chosen" : ""}
                  onClick={() =>
                    perform(async () => {
                      await flush();
                      setReview(true);
                    })
                  }
                >
                  {t("Review", "مراجعة")}
                </button>
                {word && (
                  <button
                    aria-pressed={false}
                    disabled={busy || !!plan || listening}
                    title={t(
                      "Read this document beside its translation",
                      "اقرأ هذا المستند بجانب ترجمته",
                    )}
                    onClick={() => leave("compare")}
                  >
                    <Languages />
                    {t("Translation mode", "وضع الترجمة")}
                  </button>
                )}
                <div className="spacer" />
                <button
                  className={"assistantToggle " + (assistant ? "chosen" : "")}
                  aria-expanded={assistant}
                  disabled={!!plan || listening}
                  onClick={() => setAssistant(!assistant)}
                >
                  <Sparkles />
                  {t("Assistant", "المساعد")}
                </button>
                {current.previous && (
                  <button disabled={busy || !!plan} onClick={undo}>
                    <Undo2 />
                    {t("Undo last edit", "التراجع")}
                  </button>
                )}
              </div>
              <div className="canvas" inert={!!plan || busy}>
                <Editor
                  key={`${current.id}-${loaded}`}
                  id={current.id}
                  ref={editor}
                  arabic={arabic}
                  onDirty={setDirty}
                  onReady={() => setReady(true)}
                  onSelect={setSelection}
                  onSave={(data) =>
                    void perform(() => saveRef.current(false, false, data))
                  }
                />
                {review && (
                  <div className="review">
                    <h3>{t("Paragraph review", "مراجعة الفقرات")}</h3>
                    {current.source && (
                      <div className="guide">
                        <ShieldCheck />
                        <div>
                          Stamp Check · {current.findings?.length || 0} findings
                          <p>
                            Checks numbers, dates, codes and tags. Numbers
                            written as words, Hijri dates and codes containing
                            Arabic letters are not supported.
                          </p>
                        </div>
                      </div>
                    )}
                    {current.body.split("\n").map(
                      (line, i) =>
                        line && (
                          <div className="segment" key={i}>
                            <b>{i + 1}</b>
                            <div>
                              {current.source && (
                                <p dir="auto">
                                  {current.source.split("\n")[i]}
                                </p>
                              )}
                              <p dir="auto">{line}</p>
                              {current.findings
                                ?.filter((f) => f.paragraph === i + 1)
                                .map((f, n) => (
                                  <p key={n} className="finding">
                                    {f.rule} <bdi>{f.expected || f.found}</bdi>
                                  </p>
                                ))}
                            </div>
                          </div>
                        ),
                    )}
                    <p>
                      {t(
                        "Draft only. Human review is required.",
                        "مسودة فقط. المراجعة البشرية مطلوبة.",
                      )}
                    </p>
                  </div>
                )}
              </div>
              {!assistant && attached && !review && (
                <button className="askThis" onClick={() => setAssistant(true)}>
                  <Sparkles />
                  {t("Ask about this selection", "اسأل عن النص المحدد")}
                </button>
              )}
            </section>
            {assistant && (
            <section className="chat">
              <div className="toolbar" inert={listening}>
                <Sparkles />
                <strong>{t("Assistant", "المساعد")}</strong>
                <div className="spacer" />
                <button
                  className="icon"
                  aria-label="Job settings"
                  onClick={settings}
                >
                  <Settings2 />
                </button>
                <button
                  className="icon"
                  aria-label={t("Close Assistant", "إغلاق المساعد")}
                  disabled={!!plan}
                  onClick={() => setAssistant(false)}
                >
                  <X />
                </button>
              </div>
              <div className="messages" ref={chat} inert={listening}>
                <Mark />
                <h3>{t("How can I help?", "كيف يمكنني المساعدة؟")}</h3>
                <p>
                  {t(
                    "Ask for any edit, or select text first and say what to do with it. Formatting a selection happens at once. For anything else you see a plan first.",
                    "اطلب أي تعديل أو حدد نصاً أولاً ثم اطلب ما تريد. ينفذ تنسيق النص المحدد فوراً وتظهر خطة قبل أي تغيير آخر.",
                  )}
                </p>
                <div className="suggestions">
                  {[
                    ...(word
                      ? [
                          "Make all headings bold and 14 point",
                          "Translate to Arabic",
                        ]
                      : extension === "xlsx"
                        ? ["Make the header row bold", "What is in this workbook?"]
                        : ["Make all slide titles bold", "Summarise this deck"]),
                  ].map((x) => (
                    <button
                      disabled={!!plan || busy}
                      key={x}
                      onClick={() =>
                        x === "Translate to Arabic" &&
                        !current.cloud &&
                        !ws.local
                          ? settings()
                          : send(x)
                      }
                    >
                      {x}
                      <ArrowRight />
                    </button>
                  ))}
                </div>
                {current.messages.map((m, i) => (
                  <div className={m.role} key={i} dir="auto">
                    {m.text}
                  </div>
                ))}
                {asked && (
                  <div className="user" dir="auto">
                    {asked}
                  </div>
                )}
                {thinking && (
                  <div className="working" role="status">
                    {t("Working on it…", "جار العمل…")} {progress}
                    <button className="border" onClick={() => invoke("chat_stop")}>
                      <Square />
                      {t("Stop", "إيقاف")}
                    </button>
                  </div>
                )}
                {plan && (
                  <>
                    <div className="plan">
                      <strong>{t("Proposed changes", "تغييرات مقترحة")}</strong>
                      <p dir="auto">{plan}</p>
                      <div className="row">
                        <button
                          className="primary"
                          onClick={() => decide(true)}
                        >
                          <Check />
                          {t("Run", "تنفيذ")}
                        </button>
                        <button onClick={() => decide(false)}>
                          {t("Cancel", "إلغاء")}
                        </button>
                      </div>
                    </div>
                  </>
                )}
              </div>
              <div className="compose">
                {listening && (
                  <div className="dictating" role="status">
                    Dictating on device · {speechArabic ? "العربية" : "English"}
                    <button
                      aria-label="Cancel dictation"
                      onClick={() =>
                        call("voice_stop", { cancel: true }).catch((e) =>
                          setError(String(e)),
                        )
                      }
                    >
                      <X />
                    </button>
                  </div>
                )}
                {picking && (
                  <div className="skillMenu" role="listbox">
                    {ws.skills.map((s) => (
                      <button
                        key={s.id}
                        role="option"
                        aria-selected={using?.id === s.id}
                        onClick={() => {
                          setUsing(s);
                          setPicking(false);
                          if (prompt.startsWith("/")) setPrompt("");
                        }}
                      >
                        <span className="pill">{taskName(s)}</span>
                        <span dir="auto">{s.title}</span>
                      </button>
                    ))}
                  </div>
                )}
                {(selection || using) && (
                  <div className="attached">
                    {using && (
                      <span className="chip">
                        <Layers3 />
                        <span dir="auto">{using.title}</span>
                        <button
                          aria-label={t("Remove skill", "إزالة المهارة")}
                          onClick={() => setUsing(undefined)}
                        >
                          <X />
                        </button>
                      </span>
                    )}
                    {selection &&
                      (selection.offer ? (
                        <button
                          className="chip offer"
                          onClick={() =>
                            setSelection({ ...selection, offer: false })
                          }
                        >
                          <Plus />
                          {t("Use", "استخدم")} <bdi>{selection.label}</bdi>
                        </button>
                      ) : (
                        <span className="chip" title={selection.label}>
                          <TextSelect />
                          <span dir="auto">{selection.label}</span>
                          <button
                            aria-label={t("Remove selection", "إزالة التحديد")}
                            disabled={!!plan || busy}
                            onClick={() => setSelection(undefined)}
                          >
                            <X />
                          </button>
                        </span>
                      ))}
                    {attached && !using && (
                      <button
                        className="chip offer"
                        disabled={!!plan || busy || listening}
                        title={t(
                          "English to Arabic, or Arabic to English. You see the translation before it goes in.",
                          "من الإنجليزية إلى العربية أو العكس. تظهر الترجمة قبل إدراجها.",
                        )}
                        onClick={() =>
                          void send(
                            [t("Translate the selection", "ترجم النص المحدد"), prompt.trim()]
                              .filter(Boolean)
                              .join(". "),
                            undefined,
                            true,
                          )
                        }
                      >
                        <Languages />
                        {t("Translate", "ترجمة")}
                      </button>
                    )}
                  </div>
                )}
                <textarea
                  placeholder={
                    using
                      ? t(
                          "Add a note, or just press Send",
                          "أضف ملاحظة أو اضغط إرسال",
                        )
                      : attached
                        ? t(
                            "What should happen to the selection?",
                            "ماذا تريد أن تفعل بالنص المحدد؟",
                          )
                        : t(
                            "Ask for an edit, or type / for a skill",
                            "اطلب تعديلاً أو اكتب / لاختيار مهارة",
                          )
                  }
                  value={prompt}
                  disabled={!!plan || busy || listening}
                  onChange={(e) => {
                    setPrompt(e.target.value);
                    setPicking(e.target.value === "/");
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Escape") setPicking(false);
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      void send(prompt);
                    }
                  }}
                />
                <div className="row">
                  <button
                    onClick={() => setPicking(!picking)}
                    aria-expanded={picking}
                    disabled={!!plan || busy || listening}
                  >
                    <Layers3 />
                    {t("Skills", "المهارات")}
                    <ChevronDown />
                  </button>
                  <div className="spacer" />
                  <button
                    className="icon"
                    disabled={listening}
                    title="Switch dictation language"
                    aria-label="Switch dictation language"
                    onClick={() => setSpeechArabic(!speechArabic)}
                  >
                    {speechArabic ? "AR" : "EN"}
                  </button>
                  <button
                    className="icon"
                    title={listening ? "Finish dictation" : "Dictate on device"}
                    aria-label={
                      listening ? "Finish dictation" : "Dictate on device"
                    }
                    disabled={!!plan || busy}
                    onClick={dictate}
                  >
                    {listening ? <Square /> : <Mic />}
                  </button>
                  <button
                    className="primary icon"
                    aria-label="Send"
                    disabled={
                      !!plan || (!prompt.trim() && !using) || busy || listening
                    }
                    onClick={() => send(prompt)}
                  >
                    <ArrowUp />
                  </button>
                </div>
              </div>
              <div className="mode">
                {t(
                  current.cloud
                    ? `Assistant: ${provider?.name} · Draft only`
                    : "Assistant: on this computer · Draft only",
                  current.cloud
                    ? `المساعد: ${provider?.name} · مسودة فقط`
                    : "المساعد: على هذا الجهاز · مسودة فقط",
                )}
              </div>
            </section>
            )}
          </div>
        )}
      </main>
      {deleting && (
        <div className="overlay">
          <section
            className="modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="deleteTitle"
            onKeyDown={(e) => {
              if (e.key === "Escape" && !busy) setDeleting(undefined);
            }}
          >
            <h2 id="deleteTitle">{t("Delete job?", "حذف المهمة؟")}</h2>
            <strong dir="auto">{deleting.title}</strong>
            <p>
              {t(
                "This moves the job to Trash. Files, versions and history stay on this computer. Restore it from Jobs → Trash.",
                "ستنقل المهمة إلى المهملات. تبقى الملفات والإصدارات وسجل التعديلات على الجهاز ويمكن استعادتها.",
              )}
            </p>
            <div className="actions">
              <button
                autoFocus
                disabled={busy}
                onClick={() => setDeleting(undefined)}
              >
                {t("Cancel", "إلغاء")}
              </button>
              <button
                className="deleteJob border"
                disabled={busy}
                onClick={() => moveJob(deleting)}
              >
                <Trash2 />
                {t("Move to Trash", "نقل إلى المهملات")}
              </button>
            </div>
          </section>
        </div>
      )}
      {losses && (
        <div className="overlay">
          <section
            className="modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="lossTitle"
          >
            <h2 id="lossTitle">
              {t("Save without these?", "الحفظ بدون هذه العناصر؟")}
            </h2>
            <p>
              {t(
                "The new version no longer has the items below. Your current file is kept as a backup either way.",
                "لا تحتوي النسخة الجديدة على العناصر التالية. ستبقى نسخة احتياطية من ملفك الحالي.",
              )}
            </p>
            <pre dir="auto">{losses.list.join("\n")}</pre>
            <div className="actions">
              <button
                autoFocus
                disabled={busy}
                onClick={() => setLosses(undefined)}
              >
                {t("Cancel", "إلغاء")}
              </button>
              <button
                className="primary"
                disabled={busy}
                onClick={() => perform(() => store(losses.as, true))}
              >
                {t("Save anyway", "حفظ على أي حال")}
              </button>
            </div>
          </section>
        </div>
      )}
      {modal && (
        <div
          className="overlay"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget && !busy) close();
          }}
        >
          <form
            role="dialog"
            className={
              "modal " +
              (modal === "use" || modal === "create"
                ? "wide"
                : modal === "settings"
                  ? "settings"
                  : "")
            }
            onSubmit={(e) => {
              e.preventDefault();
              void perform(async () => {
                if (modal === "create") {
                  const tpl = await call<Template>("template_create", {
                    title,
                    body: draft,
                    description: desc,
                  });
                  await reload();
                  close();
                  setSearch("");
                  setNotice(`Saved ${tpl.title}`);
                }
                if (modal === "use")
                  await saved(
                    await call<Job>("job_create", {
                      title,
                      client,
                      template: selected?.id,
                      values,
                    }),
                  );
                if (modal === "upload")
                  await saved(
                    await call<Job>("job_create", {
                      title,
                      client,
                      blank,
                    }),
                  );
                if (modal === "skill") {
                  if (files["skill.toml"]) {
                    await call("skill_import", files);
                    await reload();
                    setSearch("");
                    setNotice("Skill installed locally");
                  }
                  close();
                }
                if (modal === "export") {
                  await call("job_export", {
                    id: current?.id,
                    format: (
                      e.nativeEvent as SubmitEvent
                    ).submitter?.getAttribute("value"),
                  });
                  close();
                  setNotice("Draft exported");
                }
                if (modal === "settings") {
                  if (key) {
                    setHint(
                      await call<string>("provider_save_key", {
                        provider: providerId,
                        key,
                      }),
                    );
                    setKey("");
                  }
                  if (current) {
                    const updated = await call<Job>("job_settings", {
                      id: current.id,
                      skill: skillId,
                      model,
                      cloud,
                      provider: providerId,
                      consent: cloud,
                    });
                    setJob(updated);
                    setPlan("");
                    await reload();
                  }
                  close();
                  setNotice("Settings saved");
                }
              });
            }}
          >
            <div className="row">
              <h2>
                {
                  {
                    create: t("New template", "قالب جديد"),
                    use: selected?.title,
                    upload:
                      blank === "xlsx" ? "New workbook" : "New presentation",
                    import: t("Import skill", "استيراد مهارة"),
                    skill: skill?.title,
                    settings: current
                      ? t("Job settings", "إعدادات المهمة")
                      : t("Settings", "الإعدادات"),
                    export: t("Export draft", "تصدير المسودة"),
                  }[modal]
                }
              </h2>
              <div className="spacer" />
              <button
                type="button"
                aria-label="Close"
                className="icon"
                onClick={close}
              >
                <X />
              </button>
            </div>
            {modal === "create" && (
              <div className="columns">
                <div>
                  <label>
                    Template name
                    <input
                      required
                      maxLength={100}
                      value={title}
                      onChange={(e) => setTitle(e.target.value)}
                      placeholder="Payment notice"
                    />
                  </label>
                  <label>
                    Description
                    <input
                      value={desc}
                      onChange={(e) => setDesc(e.target.value)}
                      placeholder="What is this template for?"
                    />
                  </label>
                  <label>
                    Document body
                    <textarea
                      required
                      rows={10}
                      dir="auto"
                      value={draft}
                      onChange={(e) => setDraft(e.target.value)}
                      placeholder={
                        "# Payment notice\n\nDear {{name}},\n\nYour payment of AED {{amount}} is due on {{date}}."
                      }
                    />
                  </label>
                </div>
                <div className="help">
                  <FilePlus2 />
                  <h3>Build once, reuse often</h3>
                  <p>
                    Use # for a title and ## for a heading. Insert a field with
                    double braces. Repeated fields only need one answer.
                  </p>
                  <button
                    type="button"
                    className="border"
                    onClick={() => setDraft(draft + "{{field_name}}")}
                  >
                    + Insert field
                  </button>
                  <div className="chips">
                    {fieldNames(draft).map((k) => (
                      <span key={k}>{label(k)}</span>
                    ))}
                  </div>
                </div>
              </div>
            )}
            {modal === "use" && selected && (
              <div className="columns">
                <div>
                  <div className="pair">{titleInput}</div>
                  <div className="row">
                    <strong>Document fields</strong>
                    <div className="spacer" />
                    {selected.id === "lease" && (
                      <button
                        type="button"
                        className="link"
                        onClick={() => {
                          setValues(example);
                          setClient("Sample Properties");
                          setTitle("Marina lease");
                        }}
                      >
                        Fill sample data
                      </button>
                    )}
                  </div>
                  <div className="pair">
                    {selected.fields.map((k) => (
                      <label key={k}>
                        {label(k)}
                        <input
                          value={values[k] || ""}
                          onChange={(e) =>
                            setValues({ ...values, [k]: e.target.value })
                          }
                          required
                          maxLength={512}
                        />
                      </label>
                    ))}
                  </div>
                </div>
                <div className="help previewText">
                  <strong>Draft preview</strong>
                  {fillPreview(selected.body, values)
                    .split("\n")
                    .map(
                      (s, i) =>
                        s && (
                          <p
                            dir="auto"
                            className={s.startsWith("#") ? "bold" : ""}
                            key={i}
                          >
                            {s.replace(/^#+ /, "")}
                          </p>
                        ),
                    )}
                </div>
              </div>
            )}
            {modal === "upload" && (
              <>
                {titleInput}
                <p>
                  Create a blank .{blank} file and edit it here in{" "}
                  {blank === "xlsx" ? "GridCraft" : "DeckCraft"}.
                </p>
              </>
            )}
            {modal === "import" && (
              <>
                <p>
                  Select all three files together from one skill folder. They
                  stay on this computer.
                </p>
                <div className="drop">
                  <Upload />
                  <b>skill.toml · prompt.md · output.schema.json</b>
                  <input
                    ref={input}
                    type="file"
                    hidden
                    multiple
                    onChange={(e) => {
                      const items = Array.from(e.target.files || []);
                      e.target.value = "";
                      void perform(async () => {
                        const f = await skillFiles(items);
                        const s = await call<Skill>("skill_preview", f);
                        setFiles(f);
                        setSkill(s);
                        setModal("skill");
                      });
                    }}
                  />
                  <button
                    type="button"
                    className="border"
                    onClick={() => input.current?.click()}
                  >
                    Choose files
                  </button>
                </div>
                <p>
                  Only translation instructions are allowed. No scripts, tools
                  or external schemas.
                </p>
              </>
            )}
            {modal === "skill" && skill && (
              <>
                <p>
                  Reader · v{skill.version} · Temperature{" "}
                  {Number(skill.temperature.toFixed(3))} ·{" "}
                  {skill.max_output_tokens} tokens
                </p>
                <pre dir="auto">{skill.prompt}</pre>
                <div className="chips">
                  {skill.checks.map((x) => (
                    <span key={x}>{x}</span>
                  ))}
                </div>
                <p>
                  Review the prompt before installing. Only install skills from
                  a trusted source.
                </p>
              </>
            )}
            {modal === "settings" && (
              <>
                {preferences.appearance}
                {preferences.library}
                <h3>{current ? "This job" : "Your own AI account"}</h3>
                {current && (
                  <label>
                    Translation skill
                    <select
                      value={skillId}
                      onChange={(e) => setSkillId(e.target.value)}
                    >
                      {ws.skills
                        .filter((x) => (x.task ?? "translate") === "translate")
                        .map((x) => (
                        <option value={x.id} key={x.id}>
                          {x.title}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <div className="providers" role="radiogroup" aria-label="AI provider">
                  {ws.providers.map((p) => (
                    <button
                      type="button"
                      role="radio"
                      key={p.id}
                      aria-checked={p.id === providerId}
                      className={p.id === providerId ? "chosen" : ""}
                      onClick={() => {
                        pickProvider(p.id);
                        setModel("");
                        setCloud(false);
                      }}
                    >
                      {p.name}
                      <small>
                        {p.local
                          ? "Runs on this computer"
                          : p.id === "openrouter"
                            ? "One key, many models"
                            : "Your own key"}
                      </small>
                    </button>
                  ))}
                </div>
                <button
                  type="button"
                  className="link"
                  onClick={() =>
                    perform(async () => {
                      await call("provider_key_page", { provider: providerId });
                    })
                  }
                >
                  {chosen?.local
                    ? "How to start the LM Studio server"
                    : `Get a key from ${chosen?.name}`}
                  <ExternalLink />
                </button>
                <label>
                  <span>
                    <KeyRound /> {chosen?.name} API key
                  </span>
                  <input
                    autoComplete="off"
                    type="password"
                    placeholder={
                      hint
                        ? "Saved ····" + hint
                        : chosen?.local
                          ? "Only if you turned on authentication"
                          : "Stored in the system keychain"
                    }
                    value={key}
                    onChange={(e) => setKey(e.target.value)}
                  />
                </label>
                {hint && (
                  <button
                    type="button"
                    className="link"
                    onClick={() =>
                      perform(async () => {
                        await call("provider_delete_key", {
                          provider: providerId,
                        });
                        setHint("");
                        setCloud(false);
                        setKey("");
                      })
                    }
                  >
                    Remove key
                  </button>
                )}
                {current && (
                  <>
                    <label>
                      Model for this job
                      <input
                        value={model}
                        onChange={(e) => setModel(e.target.value)}
                        placeholder="Model name"
                        list="modelNames"
                        required={cloud}
                      />
                      <datalist id="modelNames">
                        {names.map((n) => (
                          <option value={n} key={n} />
                        ))}
                      </datalist>
                    </label>
                    <button
                      type="button"
                      className="link"
                      disabled={busy || (!hint && !key && !chosen?.local)}
                      onClick={() =>
                        perform(async () => {
                          if (key) {
                            setHint(
                              await call<string>("provider_save_key", {
                                provider: providerId,
                                key,
                              }),
                            );
                            setKey("");
                          }
                          const found = await call<string[]>(
                            "provider_list_models",
                            { provider: providerId },
                          );
                          setNames(found);
                          if (found.length === 1) setModel(found[0]);
                          setNotice(`${found.length} models found`);
                        })
                      }
                    >
                      {names.length
                        ? `${names.length} models · type to search`
                        : "Load the list of models"}
                    </button>
                    <label className="consent">
                      <input
                        type="checkbox"
                        checked={cloud}
                        onChange={(e) => setCloud(e.target.checked)}
                      />
                      {chosen?.local
                        ? `Use ${chosen.name} for edits and translation in this job. It runs on this computer.`
                        : `Text from this job will be sent to ${chosen?.name}. Check that your client allows this.`}
                    </label>
                  </>
                )}
                <p>
                  <LockKeyhole /> New jobs stay on this computer. The Doer plans
                  edits and the Reader translates. With your own key switched on
                  for a job, both use that provider instead.
                </p>
              </>
            )}
            {modal === "export" && (
              <p>
                Choose a new filename. Exports are drafts, not certified
                translations.
              </p>
            )}
            <div className="actions">
              <button type="button" onClick={close}>
                {t("Cancel", "إلغاء")}
              </button>
              {modal === "export" && word && (
                <button className="border" value="pdf">
                  PDF
                </button>
              )}
              {modal !== "import" && (
                <button className="primary" disabled={busy} value={extension}>
                  {
                    {
                      create: "Save template",
                      use: "Create Word draft",
                      upload: blank ? "Create file" : "Choose file",
                      skill: files["skill.toml"] ? "Install skill" : "Done",
                      settings: "Save settings",
                      export: word ? "Word (.docx)" : `Export .${extension}`,
                    }[modal]
                  }
                  <ArrowRight />
                </button>
              )}
            </div>
          </form>
        </div>
      )}
      {(error || busy || notice) && (
        <div role="status" className={"toast " + (error ? "error" : "")}>
          {error || (busy ? "Working…" : notice)}
          {error && (
            <button aria-label="Dismiss" onClick={() => setError("")}>
              <X />
            </button>
          )}
        </div>
      )}
    </div>
  );
}
keepAwake(window);
createRoot(document.getElementById("root")!).render(<App />);
