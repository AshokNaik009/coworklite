import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, Download, FolderOpen, Moon, Sun } from "lucide-react";

const labels = {
  reader: ["Reader", "Gemma 4 E4B"],
  vision: ["Vision projector", "Reader companion"],
  doer: ["Default Doer", "Qwen3.5 9B"],
  large: ["Optional Doer", "Qwen3.5 27B · 32 GB RAM"],
  speech: ["Speech to text", "Whisper medium · English and Arabic"],
};
type Model = {
  role: keyof typeof labels;
  size: number;
  downloaded: number;
  state: string;
};
/** Nothing in the app runs these yet, so they are not offered for download. */
const unused = ["vision", "large"];
const gb = (n: number) => `${(n / 1e9).toFixed(2)} GB`;

export function usePreferences(open: boolean, local: boolean) {
  const [dark, setDark] = useState(
    () => localStorage.getItem("appearance") === "dark",
  );
  const [models, setModels] = useState<Model[]>([]);
  const [active, setActive] = useState("");
  const [error, setError] = useState("");
  const [verified, setVerified] = useState<Record<string, string>>({});
  useEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    localStorage.setItem("appearance", dark ? "dark" : "light");
  }, [dark]);
  useEffect(() => {
    if (!open) return;
    let live = true;
    const refresh = () =>
      invoke<Model[]>("model_inventory", { data: {} })
        .then((rows) => {
          if (live) setModels(rows);
        })
        .catch((e) => {
          if (live) setError(String(e));
        });
    void refresh();
    const timer = window.setInterval(refresh, active ? 1000 : 5000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [open, active]);
  async function run(role: string, cmd: string) {
    setError("");
    setActive(role);
    try {
      const result = await invoke<Model[] | string>(cmd, { data: { role } });
      if (Array.isArray(result)) setModels(result);
      setVerified((prev) => ({
        ...prev,
        [role]: typeof result === "string" ? result : "Verified",
      }));
    } catch (e) {
      if (String(e) !== "Cancelled") setError(String(e));
    } finally {
      setActive("");
    }
  }
  const appearance = (
    <div className="appearance">
      <strong>Appearance</strong>
      <div className="switcher">
        <button
          type="button"
          aria-pressed={!dark}
          onClick={() => setDark(false)}
        >
          <Sun />
          Light
        </button>
        <button type="button" aria-pressed={dark} onClick={() => setDark(true)}>
          <Moon />
          Dark
        </button>
      </div>
    </div>
  );
  const row = ({ role, size, state, downloaded }: Model) => {
        const installed = state === "Downloaded";
        const running = active === role;
        const status = running
          ? downloaded >= size
            ? "Checking…"
            : "Installing…"
          : installed
            ? verified[role] || state
            : state;
        return (
          <div className="modelRow" key={role}>
            <div>
              <strong>{labels[role][0]}</strong>
              <p>{labels[role][1]}</p>
              <small>
                {downloaded > 0 && !installed ? `${gb(downloaded)} / ` : ""}
                {gb(size)} · {status}
              </small>
              {(running || state === "Partial") && (
                <progress value={downloaded} max={size} />
              )}
            </div>
            {(installed || !unused.includes(role)) && <div className="row">
              {state === "Not installed" && (
                <button
                  type="button"
                  disabled={!!active}
                  title="Install from file"
                  aria-label={`Install ${role} from file`}
                  onClick={() => run(role, "model_install_file")}
                >
                  <FolderOpen />
                </button>
              )}
              <button
                type="button"
                disabled={!!active || state === "Invalid file"}
                className={installed ? "border" : "primary"}
                onClick={() =>
                  run(role, installed ? "model_verify" : "model_download")
                }
              >
                {installed ? (
                  <>
                    Verify
                    <ArrowRight />
                  </>
                ) : (
                  <>
                    {downloaded ? "Resume" : "Download"}
                    <Download />
                  </>
                )}
              </button>
            </div>}
          </div>
        );
      };
  const library = (
    <section className="models">
      <h3>Local models</h3>
      <p>
        {local
          ? "The Doer plans edits and answers questions. The Reader translates. Both run on this computer."
          : "Downloads available. This build has no inference engine."}{" "}
        With Whisper downloaded, dictation uses it instead of macOS.
      </p>
      {models.filter((m) => !unused.includes(m.role)).map(row)}
      <details>
        <summary>Not used yet</summary>
        <p>
          Scan reading and the 27B Doer are not connected yet. You do not need
          these files.
        </p>
        {models.filter((m) => unused.includes(m.role)).map(row)}
      </details>
      {error && <p role="alert">{error}</p>}
      <p>
        Downloads use pinned Hugging Face files. SHA-256 is checked before
        installation. No document text is sent.
      </p>
    </section>
  );
  /** Only the models the app needs, for the first run. */
  const essentials = (
    <section className="models">
      {models
        .filter((m) => ["doer", "reader", "speech"].includes(m.role))
        .map(row)}
      {error && <p role="alert">{error}</p>}
    </section>
  );
  return { appearance, library, essentials, dark, toggle: () => setDark(!dark) };
}
