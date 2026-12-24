// Run from the workspace root. Only the IPC transport is replaced: all data,
// previews and edits come from the Rust engine and the installed Craft CLI.
import { chromium } from "playwright";
import { spawn, execFileSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { createInterface } from "node:readline";
import assert from "node:assert/strict";

const engine = spawn("target/debug/examples/walkthrough", {
  stdio: ["pipe", "pipe", "inherit"],
});
const callbacks = [];
createInterface({ input: engine.stdout }).on("line", (line) =>
  callbacks.shift()(JSON.parse(line)),
);
const browser = await chromium.launch({ channel: "chrome" });
const viewport = { width: 1440, height: 930 };
const context = await browser.newContext({
  viewport,
  recordVideo: { dir: ".m0", size: viewport },
});
const page = await context.newPage();
page.setDefaultTimeout(8000);
const video = page.video();
const recording = await video.path();
const requests = [];
await page.exposeFunction(
  "officeCommand",
  (cmd, { data }) =>
    new Promise((resolve, reject) => {
      callbacks.push((response) => {
        if (response.error) {
          console.error(cmd, response.error);
          reject(new Error(response.error));
          return;
        }
        requests.push({ cmd, value: response.value });
        resolve(response.value);
      });
      engine.stdin.write(JSON.stringify({ cmd, data }) + "\n");
    }),
);
await page.addInitScript(() => {
  window.__TAURI_INTERNALS__ = { invoke: window.officeCommand };
});
const click = async (name) =>
  page.getByRole("button", { name, exact: true }).first().click();
const caption = async (text) => {
  await page.evaluate((text) => {
    let bar = document.querySelector("#guide");
    if (!bar) {
      document.querySelector(".app").style.height = "calc(100dvh - 62px)";
      bar = document.createElement("div");
      bar.id = "guide";
      bar.style.cssText =
        'position:fixed;bottom:0;left:0;right:0;background:#273244;color:white;font:500 19px/62px "Inter Variable";text-align:center;z-index:50';
      document.body.append(bar);
    }
    bar.textContent = text;
  }, text);
  await page.waitForTimeout(1100);
};
async function capture(name) {
  await page.waitForTimeout(850);
  await page.screenshot({
    path: `docs/demo/${name}.png`,
    clip: { x: 0, y: 0, width: 1440, height: 868 },
  });
  await page.waitForTimeout(1500);
}
try {
  await page.goto("http://127.0.0.1:4127");
  await page.getByText("Residential lease", { exact: true }).waitFor();
  await caption("01   /   Choose a reusable template or start your own.");
  await capture("01-library");
  await click("New template");
  await page
    .getByPlaceholder("Payment notice", { exact: true })
    .fill("Payment reminder");
  await page
    .getByPlaceholder("What is this template for?")
    .fill("A short notice for a recurring payment.");
  await page
    .locator("textarea")
    .pressSequentially(
      "# Payment reminder\n\nDear {{tenant}},\n\nYour payment of AED {{rent}} is due on {{date}}.\n\nReference: {{reference}}",
      { delay: 22 },
    );
  await caption(
    "02   /   Write {{field_name}} for each value that changes from job to job.",
  );
  await capture("02-create");
  await click("Save template");
  await page.getByText("Payment reminder", { exact: true }).waitFor();
  await page.reload();
  await page.getByText("Payment reminder", { exact: true }).waitFor();
  await caption(
    "03   /   Saved templates stay on this computer. Try the built-in lease.",
  );
  await page
    .locator("article")
    .filter({ hasText: "Residential lease" })
    .getByText("Use template")
    .click();
  await click("Fill sample data");
  await caption(
    "04   /   Check the details, then create a new Word draft. The master stays untouched.",
  );
  await capture("03-fill");
  await click("Create Word draft");
  await page.locator("img.doc").waitFor();
  const revision = requests.find((x) => x.cmd === "job_create").value.revision;
  await caption(
    "05   /   The preview is rendered from the Word file. Ask for a rent change.",
  );
  await capture("04-draft");
  await page
    .locator(".compose textarea")
    .pressSequentially("Change the rent to AED 6,000", { delay: 60 });
  await click("Send");
  await page.getByText("Proposed changes").waitFor();
  await caption(
    "06   /   Read the matching paragraph. Run applies the edit; Cancel leaves the file alone.",
  );
  await capture("05-plan");
  await click("Run");
  await page.getByText("Undo last edit").waitFor();
  await page.locator("img.doc").waitFor();
  assert.match(
    requests.find((x) => x.cmd === "chat_decide").value.body,
    /AED 6,000/,
  );
  await caption(
    "07   /   Check the new amount in section 03. Undo restores the previous Word file.",
  );
  await page.waitForTimeout(2800);
  await capture("06-edited");
  await click("Undo last edit");
  await page.getByText("Previous version restored").waitFor();
  assert.equal(
    requests.find((x) => x.cmd === "run_undo").value.revision,
    revision,
  );
  await page.waitForTimeout(1700);
  await click("Export");
  await caption(
    "08   /   Export a draft as Word or PDF. A sworn translator still needs to review it.",
  );
  await click("Word (.docx)");
  await page.getByText("Draft exported").waitFor();
  await page.waitForTimeout(1800);
  await click("Skills");
  await click("Import skill");
  await caption(
    "09   /   Select the three files for a trusted local skill. No data is uploaded.",
  );
  const names = ["skill.toml", "prompt.md", "output.schema.json"];
  const files = await Promise.all(
    names.map(async (name) => {
      const text = await readFile(
        `docs/examples/skills/uae-lease-clause/${name}`,
        "utf8",
      );
      return {
        name,
        mimeType: "text/plain",
        buffer: Buffer.from(
          text
            .replace("uae-lease-clause", "office-tenancy")
            .replace(
              "Translate a UAE lease clause",
              "Office tenancy terminology",
            ),
        ),
      };
    }),
  );
  await page.locator("input[type=file]").setInputFiles(files);
  await page
    .getByRole("button", { name: "Install skill", exact: true })
    .waitFor();
  await caption(
    "10   /   Inspect the instructions and checks before installing the skill.",
  );
  await capture("07-import");
  await click("Install skill");
  await page.getByText("Skill installed locally").waitFor();
  await page.reload();
  await click("Skills");
  await page.getByText("Office tenancy terminology").waitFor();
  await caption(
    "11   /   The skill is now in the library. Select it in the job’s settings.",
  );
  await capture("08-skills");
  await click("Settings");
  await click("Dark");
  await page.getByText("Optional Doer").waitFor();
  await caption(
    "12   /   Pick a theme and review model downloads. This demo uses an empty model folder.",
  );
  await capture("09-settings");
  await click("Cancel");
  await page.reload();
  await click("Marina lease");
  await page.locator("img.doc").waitFor();
  assert.equal(await page.locator("html").getAttribute("data-theme"), "dark");
  await click("Quick text edit");
  await page
    .getByLabel("Paragraph 2", { exact: true })
    .fill("Reference: DXB-2026-014 | Dubai Marina, UAE");
  const parties = page.getByLabel("Paragraph 5", { exact: true });
  await parties.evaluate((field) => {
    field.focus();
    field.setSelectionRange(field.value.length, field.value.length);
  });
  await parties.pressSequentially(" Both parties agree.", { delay: 65 });
  await page.locator(".editScroll").evaluate((pane) => (pane.scrollTop = 0));
  await caption(
    "13   /   Type directly in the document. Save all your changes together without AI.",
  );
  await capture("10-manual");
  await click("Save changes");
  await page.getByText("Undo last edit").waitFor();
  assert.match(
    requests.find((r) => r.cmd === "manual_edit").value.body,
    /Dubai Marina, UAE/,
  );
  assert.match(
    requests.find((r) => r.cmd === "manual_edit").value.body,
    /Tenant\)\. Both parties agree\./,
  );
  await page
    .locator(".compose textarea")
    .fill("Change the reference number from DXB to SSE");
  await click("Send");
  await page.getByText("Proposed changes").waitFor();
  await caption(
    "14   /   Review the exact reference and the paragraphs that will change.",
  );
  await capture("11-reference");
  await click("Run");
  await page.getByText("New version saved", { exact: true }).waitFor();
  await page.locator("img.doc").waitFor();
  assert.equal(
    requests
      .filter((r) => r.cmd === "chat_decide")
      .at(-1)
      .value.body.match(/SSE-2026-014/g)?.length,
    2,
  );
  await page.waitForTimeout(3900);
  await capture("12-dark");
  await caption(
    "15   /   Open in WordCraft launches the full editor. On Mac, the microphone drafts text for review before Send.",
  );
  await page.getByRole("button", { name: "Dictate on device" }).hover();
  await capture("13-native-controls");
  await click("Light mode");
  await click("Guide");
  await caption(
    "16   /   Guide explains which model to get and how to give clear instructions.",
  );
  await capture("14-guide");
  await page.getByText("Open model settings").scrollIntoViewIfNeeded();
  await page.waitForTimeout(2400);
  await click("Open model settings");
  await page.getByText("Optional Doer").waitFor();
  await caption(
    "17   /   Download Reader first. Use Verify in a local build to check that it runs.",
  );
  await page.waitForTimeout(2800);
  await click("Cancel");
  await click("Try a sample lease");
  await caption(
    "18   /   Start with fictional data. The practice job needs no model or API key.",
  );
  await click("Create Word draft");
  await page.locator("img.doc").waitFor();
  await page.waitForTimeout(1800);
  await click("Templates");
  await caption(
    "Open Office file   /   Reopen the exported DOCX. The app works on a copy, not the original.",
  );
  await click("Open Office file");
  await page.locator("img.doc").waitFor();
  assert.equal(
    requests.find((r) => r.cmd === "document_add").value.title,
    "Export",
  );
  await capture("19-import-docx");
  await click("Templates");
  for (const [type, app, shot] of [
    ["Spreadsheet", "GridCraft", "15-workbook"],
    ["Presentation", "DeckCraft", "16-slides"],
  ]) {
    await click(type);
    await click("Create file");
    await page.getByText(`Open in ${app}`, { exact: true }).waitFor();
    await caption(
      `${app}   /   Open the working copy in the desktop editor. Save and quit to review the changes here.`,
    );
    await capture(shot);
    await click("Templates");
  }
  await click("Jobs");
  await click("Delete job: Practice lease");
  await caption(
    "19   /   Delete a practice job without losing the source or revision history.",
  );
  await capture("17-delete");
  await click("Move to Trash");
  await page.getByText("Job moved to Trash").waitFor();
  await click("Trash");
  await page.getByRole("button", { name: "Restore", exact: true }).waitFor();
  await caption("20   /   Jobs → Trash → Restore brings the same job back.");
  await capture("18-restore");
  await click("Restore");
  await page.getByText("Job restored").waitFor();
  await click("All jobs");
  await page
    .getByRole("button", { name: "Delete job: Practice lease" })
    .waitFor();
  await caption(
    "Cowork Lite   /   Synthetic demo. A sworn translator must review the final document.",
  );
  await page.waitForTimeout(2600);
} catch (error) {
  console.error((await page.locator("body").innerText()).slice(-400));
  throw error;
} finally {
  await context.close();
  await browser.close();
  engine.stdin.end();
}
execFileSync(process.env.FFMPEG || "ffmpeg", [
  "-hide_banner",
  "-loglevel",
  "error",
  "-n",
  "-i",
  recording,
  "-c:v",
  "libx264",
  "-crf",
  "18",
  "-pix_fmt",
  "yuv420p",
  "-movflags",
  "+faststart",
  process.env.DEMO_FILE || "docs/demo/cowork-lite-walkthrough.mp4",
]);
