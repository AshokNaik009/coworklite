import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  ArrowUp,
  BookOpen,
  Check,
  ChevronDown,
  ChevronLeft,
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
  Minus,
  Monitor,
  Moon,
  Sun,
  PanelLeft,
  Plus,
  Search,
  Settings2,
  ShieldCheck,
  Sparkles,
  Undo2,
  Upload,
  X,
  ZoomIn,
} from "lucide-react";
import "@fontsource-variable/inter";
import "@fontsource-variable/space-grotesk";
import "@fontsource/space-mono/latin-400.css";
import "@fontsource-variable/noto-sans-arabic";
import "./style.css";
import "./theme.css";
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
  source: string;
  status: string;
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
  provider: string;
  local: boolean;
};
type Panel = "templates" | "skills" | "jobs" | "editor";
type Modal =
  | "manual"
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
    provider: "",
    local: false,
  });
  const [panel, setPanel] = useState<Panel>("templates");
  const [paragraph, setParagraph] = useState(0);
  const [edited, setEdited] = useState("");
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
  const paragraphs = (job?.body || "")
    .split("\n")
    .map((line) => line.replace(/^#{1,2} /, "").trim());
  const chooseParagraph = (i: number) => {
    setParagraph(i);
    setEdited(paragraphs[i] || "");
  };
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
  const [preview, setPreview] = useState(""),
    [page, setPage] = useState(1),
    [zoom, setZoom] = useState(100),
    [review, setReview] = useState(false);
  const input = useRef<HTMLInputElement>(null),
    chat = useRef<HTMLDivElement>(null);
  const t = (en: string, ar: string) => (arabic ? ar : en);
  const current = panel === "editor" ? job : undefined;
  const preferences = usePreferences(modal === "settings", ws.local);
  const visible = (text: string) =>
    text.toLowerCase().includes(search.toLowerCase());
  const reload = async () => setWs(await call<Workspace>("job_list"));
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
    setPreview("");
    if (!current || review) return;
    let live = true;
    call<string>("preview_get", { id: current.id, page })
      .then((img) => {
        if (live) setPreview(img);
      })
      .catch((e) => {
        if (live) setError(String(e));
      });
    return () => {
      live = false;
    };
  }, [current?.revision, page, review]);
  useEffect(() => {
    chat.current?.scrollTo(0, chat.current.scrollHeight);
  }, [plan, job]);
  const close = () => {
    setModal("");
    setError("");
    setKey("");
    setFiles({});
  };
  const navigate = (next: Panel) => {
    setPanel(next);
    setSearch("");
    setError("");
    setPlan("");
    setAsked("");
    setPrompt("");
  };
  const open = (j: Job) => {
    setJob(j);
    setPage(1);
    setReview(false);
    setZoom(100);
    navigate("editor");
    close();
  };
  const saved = async (j: Job) => {
    open(j);
    await reload();
  };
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
  const upload = () => {
    setTitle("");
    setClient("");
    setModal("upload");
  };
  const settings = () => {
    setKey("");
    setCloud(current?.cloud || false);
    setModel(current?.model || "");
    setSkillId(current?.skill || "");
    setModal("settings");
    void perform(async () =>
      setHint((await call<{ hint: string }>("model_status")).hint || ""),
    );
  };
  const send = (text: string) =>
    perform(async () => {
      if (!current || !text.trim()) return;
      const r = await call<{ description: string }>("chat_send", {
        id: current.id,
        text,
      });
      setAsked(text);
      setPlan(r.description);
      setPrompt("");
    });
  const decide = (allow: boolean) =>
    perform(async () => {
      setPlan("");
      setAsked("");
      const j = await call<Job>("chat_decide", { id: current?.id, allow });
      if (allow) {
        await saved(j);
        setNotice(t("New version saved", "تم حفظ نسخة جديدة"));
      }
    });
  const tabs: [Panel, typeof FileText, string][] = [
    ["jobs", FolderOpen, t("Jobs", "المهام")],
    ["templates", LayoutTemplate, t("Templates", "القوالب")],
    ["skills", Layers3, t("Skills", "المهارات")],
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
        ? t("Translation skills", "مهارات الترجمة")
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
      <aside>
        <div className="brand">
          <Mark />
          Cowork <em>Lite</em>
        </div>
        <button className="primary new" onClick={() => navigate("templates")}>
          <Plus />
          {t("New job", "مهمة جديدة")}
        </button>
        <nav>
          {tabs.map(([k, Icon, text]) => (
            <button
              key={k}
              className={panel === k ? "active" : ""}
              onClick={() => navigate(k)}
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
              onClick={() => open(j)}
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
      <main>
        <header>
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
            {current?.title || tabs.find(([p]) => p === panel)?.[2]}
          </strong>
          <div className="spacer" />
          <span className={"privacy " + (current?.cloud ? "cloud" : "")}>
            {current?.cloud ? <Cloud /> : <Monitor />}
            {current?.cloud
              ? `Sending to ${ws.provider}`
              : t("On this computer", "على هذا الجهاز")}
          </span>
          {current ? (
            <button className="primary" onClick={() => setModal("export")}>
              <Download />
              {t("Export", "تصدير")}
            </button>
          ) : (
            <button className="border" onClick={upload}>
              <Upload />
              {t("Open Word file", "فتح ملف وورد")}
            </button>
          )}
        </header>
        {!current ? (
          <div className="scroll">
            <section className="library">
              {panel === "templates" && (
                <div className="hero">
                  <Skyline />
                  <div>
                    <small>
                      {t(
                        "LEGAL TRANSLATION  /  UAE",
                        "الترجمة القانونية  /  الإمارات",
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
              <div className="row sectionHead">
                <h2>{heading}</h2>
                <span className="count">
                  {panel === "templates"
                    ? ws.templates.length
                    : panel === "skills"
                      ? ws.skills.length
                      : ws.jobs.length}
                </span>
                <div className="spacer" />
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
                  {ws.jobs
                    .filter((j) => visible(j.title + " " + j.client))
                    .map((j) => (
                      <button
                        className="listItem"
                        key={j.id}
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
                        <ChevronRight />
                      </button>
                    ))}
                  {!ws.jobs.length ? (
                    <div className="empty">
                      <FolderOpen />
                      <h3>{t("No jobs yet", "لا توجد مهام")}</h3>
                      <p>
                        {t(
                          "Choose a template or open a Word file to begin.",
                          "اختر قالباً أو افتح ملف وورد.",
                        )}
                      </p>
                    </div>
                  ) : (
                    !ws.jobs.some((j) => visible(j.title + " " + j.client)) &&
                    empty
                  )}
                </>
              )}
              {panel === "skills" && (
                <>
                  <p>
                    {t(
                      "Save a translation brief once, then select it in a job’s settings.",
                      "اختر تعليمات الترجمة من إعدادات المهمة.",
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
                        <span className="pill">Reader</span>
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
            <section className="viewer">
              <div className="toolbar">
                <button
                  className={!review ? "chosen" : ""}
                  onClick={() => setReview(false)}
                >
                  {t("Preview", "معاينة")}
                </button>
                <button
                  className={review ? "chosen" : ""}
                  onClick={() => setReview(true)}
                >
                  {t("Review", "مراجعة")}
                </button>
                <div className="spacer" />
                <button
                  className="border"
                  disabled={busy || !!plan || !current.body.trim()}
                  onClick={() => {
                    chooseParagraph(paragraphs.findIndex(Boolean));
                    setModal("manual");
                  }}
                >
                  {t("Edit text", "تعديل النص")}
                </button>
                {!review && (
                  <>
                    <button
                      aria-label="Zoom out"
                      className="icon"
                      onClick={() => setZoom(Math.max(60, zoom - 10))}
                    >
                      <Minus />
                    </button>
                    {zoom}%
                    <button
                      aria-label="Zoom in"
                      className="icon"
                      onClick={() => setZoom(Math.min(200, zoom + 10))}
                    >
                      <ZoomIn />
                    </button>
                  </>
                )}
              </div>
              <div className="canvas" key={current.revision}>
                {review ? (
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
                ) : preview ? (
                  <img
                    alt="Word document preview"
                    className="doc"
                    style={{ width: zoom + "%" }}
                    src={preview}
                  />
                ) : (
                  <div className="empty">
                    {error
                      ? t("Preview unavailable", "المعاينة غير متاحة")
                      : t("Rendering page…", "تحميل الصفحة…")}
                  </div>
                )}
              </div>
              <footer>
                <FileText />
                {
                  current.body
                    .split(/\s+/)
                    .filter((x) => x && !x.startsWith("#")).length
                }{" "}
                {t("words", "كلمة")}
                <div className="spacer" />
                {!review && (
                  <>
                    <button
                      aria-label="Previous page"
                      className="icon"
                      disabled={page === 1}
                      onClick={() => setPage(page - 1)}
                    >
                      <ChevronLeft />
                    </button>
                    {t("Page", "صفحة")} {page}
                    <button
                      aria-label="Next page"
                      className="icon"
                      disabled={!preview}
                      onClick={() => setPage(page + 1)}
                    >
                      <ChevronRight />
                    </button>
                  </>
                )}
              </footer>
            </section>
            <section className="chat">
              <div className="toolbar">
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
              </div>
              <div className="messages" ref={chat}>
                <Mark />
                <h3>{t("How can I help?", "كيف يمكنني المساعدة؟")}</h3>
                <p>
                  {t(
                    "I can edit this draft. You’ll see a plan before anything changes.",
                    "سأعرض خطة قبل تعديل المسودة.",
                  )}
                </p>
                <div className="suggestions">
                  {[
                    "Make all headings bold and 14 point",
                    ...(current.body.includes("AED 5,000")
                      ? ["Change the rent to AED 6,000"]
                      : []),
                    "Translate to Arabic",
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
                {current.previous && !plan && (
                  <button
                    className="link"
                    onClick={() =>
                      perform(async () => {
                        await saved(
                          await call<Job>("run_undo", { id: current.id }),
                        );
                        setNotice("Previous version restored");
                      })
                    }
                  >
                    <Undo2 />
                    {t("Undo last edit", "التراجع")}
                  </button>
                )}
                {plan && (
                  <>
                    <div className="user" dir="auto">
                      {asked}
                    </div>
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
                <textarea
                  placeholder={t("Ask for an edit…", "اطلب تعديلاً…")}
                  value={prompt}
                  disabled={!!plan || busy}
                  onChange={(e) => setPrompt(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      void send(prompt);
                    }
                  }}
                />
                <div className="row">
                  <button onClick={settings}>
                    <Languages />
                    {t("Skill", "مهارة")}
                    <ChevronDown />
                  </button>
                  <div className="spacer" />
                  <button
                    className="primary icon"
                    aria-label="Send"
                    disabled={!!plan || !prompt.trim() || busy}
                    onClick={() => send(prompt)}
                  >
                    <ArrowUp />
                  </button>
                </div>
              </div>
              <div className="mode">
                {t(
                  "Local edit commands · Draft only",
                  "أوامر محلية · مسودة فقط",
                )}
              </div>
            </section>
          </div>
        )}
      </main>
      {modal && (
        <div
          className="overlay"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget && !busy && modal !== "manual")
              close();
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
                if (modal === "manual" && current) {
                  await saved(
                    await call<Job>("manual_edit", {
                      id: current.id,
                      revision: current.revision,
                      index: paragraph,
                      text: edited,
                    }),
                  );
                  setNotice("Manual edit saved. Undo is available.");
                }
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
                    await call<Job>("document_add", { title, client }),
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
                    setHint(await call<string>("provider_save_key", { key }));
                    setKey("");
                  }
                  if (current) {
                    const updated = await call<Job>("job_settings", {
                      id: current.id,
                      skill: skillId,
                      model,
                      cloud,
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
                    manual: t("Edit document text", "تعديل نص المستند"),
                    use: selected?.title,
                    upload: t("Open Word file", "فتح ملف وورد"),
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
            {modal === "manual" && (
              <>
                <label>
                  Paragraph
                  <select
                    value={paragraph}
                    onChange={(e) => chooseParagraph(Number(e.target.value))}
                  >
                    {paragraphs.map(
                      (s, i) =>
                        s && (
                          <option key={i} value={i}>
                            {i + 1}. {s.slice(0, 52)}
                          </option>
                        ),
                    )}
                  </select>
                </label>
                <label>
                  Text
                  <textarea
                    dir="auto"
                    rows={7}
                    required
                    value={edited}
                    onChange={(e) => setEdited(e.target.value)}
                  />
                </label>
                <p>
                  Save one unique paragraph as a new Word version. The original
                  stays unchanged.
                </p>
              </>
            )}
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
                  Choose an unlocked .docx file. Your original stays untouched.
                  If saving changes its contents, import stops.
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
                <h3>{current ? "Job preferences" : "Cloud provider"}</h3>
                {current && (
                  <label>
                    Translation skill
                    <select
                      value={skillId}
                      onChange={(e) => setSkillId(e.target.value)}
                    >
                      {ws.skills.map((x) => (
                        <option value={x.id} key={x.id}>
                          {x.title}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <label>
                  <span>
                    <KeyRound /> {ws.provider} API key
                  </span>
                  <input
                    autoComplete="off"
                    type="password"
                    placeholder={
                      hint
                        ? "Saved ····" + hint
                        : "Optional · stored in system keychain"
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
                        await call("provider_delete_key");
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
                      Translation model
                      <input
                        value={model}
                        onChange={(e) => setModel(e.target.value)}
                        placeholder="Enter model ID"
                        required={cloud}
                      />
                    </label>
                    <label className="consent">
                      <input
                        type="checkbox"
                        checked={cloud}
                        onChange={(e) => setCloud(e.target.checked)}
                      />
                      Text from this job will be sent to {ws.provider}. Check
                      that your client allows this.
                    </label>
                  </>
                )}
                <p>
                  <LockKeyhole /> Cloud translation is off for new jobs. Local
                  editing uses fixed commands.{" "}
                  {ws.local
                    ? "Offline Reader enabled. The model is verified on first use."
                    : "Local inference is not enabled in this build."}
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
              {modal === "export" && (
                <button className="border" value="pdf">
                  PDF
                </button>
              )}
              {modal !== "import" && (
                <button
                  className="primary"
                  disabled={
                    busy ||
                    (modal === "manual" &&
                      edited.trim() === paragraphs[paragraph])
                  }
                  value="docx"
                >
                  {
                    {
                      create: "Save template",
                      manual: "Save changes",
                      use: "Create Word draft",
                      upload: "Choose file",
                      skill: files["skill.toml"] ? "Install skill" : "Done",
                      settings: "Save settings",
                      export: "Word (.docx)",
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
          {busy ? "Working…" : error || notice}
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
createRoot(document.getElementById("root")!).render(<App />);
