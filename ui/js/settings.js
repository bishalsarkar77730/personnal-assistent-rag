import { byId, el, icon, setText } from "./dom.js";
import { createBundle } from "./bundle.js";

const KEY_PAGE = "https://aistudio.google.com/apikey";
const OWN_WINDOW = "nova";

export function createSettings(app) {
  const form = byId("settings-form");
  const fields = [...form.querySelectorAll("[name]")];
  const key = byId("key");
  const keySave = byId("key-save");
  const keyError = byId("key-error");
  const browser = byId("browser");
  const bundle = createBundle(app, "voice", byId("voice-bundle"), {
    title: "Speech files",
    label: "Speech download",
    remove: "Remove the speech files",
    removeTitle: "Remove speech recognition?",
  });
  const spoken = createBundle(app, "speech", byId("speech-bundle"), {
    title: "Voice files",
    label: "Voice download",
    remove: "Remove the voice files",
    removeTitle: "Remove Nova\u2019s voice from this PC?",
  });
  const voiceCheck = createBundle(app, "owner", byId("owner-bundle"), {
    title: "Voice check files",
    label: "Voice check download",
    remove: "Remove the voice check files",
    removeTitle: "Remove the voice check?",
  });
  const teach = byId("owner-teach");
  const forget = byId("owner-forget");

  const read = (field) => (field.type === "checkbox" ? field.checked : field.value.trim());

  function write(field, value) {
    if (field.type === "checkbox") field.checked = Boolean(value);
    else if (field.type === "radio") field.checked = field.value === value;
    else field.value = value ?? "";
  }

  function showProblem(field, text) {
    const id = `${field.name}-problem`;
    let line = byId(id);
    if (!text) {
      line?.remove();
      field.removeAttribute("aria-invalid");
      return;
    }
    if (!line) {
      line = el("p", { class: "problem", id, role: "alert" });
      field.closest(".field").querySelector(".row-text").append(line);
    }
    setText(line, text);
    field.setAttribute("aria-invalid", "true");
  }

  function check(field) {
    if (field.name.endsWith("_model") && !field.value.trim()) return "Enter a model name.";
    if (field.name !== "ollama_url") return null;
    const url = URL.parse(field.value.trim());
    return url && /^https?:$/.test(url.protocol) ? null : "Enter an address such as http://127.0.0.1:11434";
  }

  async function save(field) {
    const problem = check(field);
    showProblem(field, problem);
    if (problem) return;
    const value = read(field);
    if (value === app.data.settings[field.name]) return;
    try {
      await app.saveSetting(field.name, value);
      app.announce("Saved");
    } catch (error) {
      if (field.matches("select, [type=checkbox], [type=radio]")) {
        for (const same of fields) if (same.name === field.name) write(same, app.data.settings[field.name]);
      }
      showProblem(field, `Not saved. ${error.message}`);
    }
  }

  async function saveKey() {
    const value = key.value.trim();
    keyError.hidden = true;
    if (!value) {
      key.focus();
      return;
    }
    keySave.disabled = true;
    key.disabled = true;
    setText(keySave, "Checking with Google");
    try {
      await app.call("set_api_key", { key: value });
      key.value = "";
      app.data.has_key = true;
      app.settingsChanged();
      app.announce("Gemini key saved");
    } catch (error) {
      setText(keyError, error.message);
      keyError.hidden = false;
    }
    setText(keySave, "Check and save");
    keySave.disabled = false;
    key.disabled = false;
    if (!keyError.hidden) key.focus();
  }

  function drawBrowsers() {
    const { browsers, default_browser: usual, settings } = app.data;
    const chosen = settings.browser;
    const missing = chosen && chosen !== OWN_WINDOW && !browsers.some(({ id }) => id === chosen);
    const choices = [
      ["", usual ? `Windows default (${usual})` : "Windows default"],
      ...browsers.map(({ id, name }) => [id, name]),
      [OWN_WINDOW, "Nova\u2019s own window"],
    ];
    if (missing) choices.push([chosen, "The one you chose (not installed)"]);
    browser.replaceChildren(...choices.map(([value, text]) => el("option", { value }, text)));
    const missingNote = byId("browser-missing");
    missingNote.hidden = !missing;
    missingNote.replaceChildren(icon("alert"), el("p", {}, missing ? `The browser you chose is no longer installed. Nova uses the Windows default${usual ? `, ${usual},` : ""} until you choose another one.` : ""));
  }

  function drawSpeech() {
    const { settings, bundles, graphics_card: card } = app.data;
    const best = byId("speech_model").querySelector("[value=large]");
    best.disabled = !card && settings.speech_model !== "large";
    setText(byId("speech-note"), card
      ? `Best understands Hindi, Hinglish and noisy rooms far better. It runs on your ${card} and lets go of it during games.`
      : "Best needs a graphics card with at least 3 GB of its own memory. This PC does not have one.");
    const ready = bundles.find(({ name }) => name === "speech")?.installed;
    setText(byId("voice_output-note"), settings.voice_from === "internet"
      ? "The text of each reply is sent to Microsoft to be spoken. Without internet, Nova uses a voice on this PC."
      : ready
        ? "Spoken on this PC in Hindi and English. Nothing is sent anywhere."
        : "Download the voice files below for a fast Hindi and English voice. Until then the text of each reply is sent to Microsoft to be spoken.");
  }

  function drawOwner() {
    const { owner } = app.data.system;
    const ready = app.data.bundles.find(({ name }) => name === "owner")?.installed;
    const teaching = owner.heard !== null;
    setText(byId("owner-note"), teaching
      ? `Listening. Say a full sentence in your usual voice, ${owner.wanted} times. Heard ${owner.heard} of ${owner.wanted}.`
      : owner.known
        ? "Nova knows your voice. It is kept on this PC as a list of numbers, not as a recording."
        : ready
          ? `Nova has not learned your voice yet. It takes ${owner.wanted} spoken sentences.`
          : "Download the voice check files below, then teach Nova your voice.");
    const bar = byId("owner-progress");
    bar.hidden = !teaching;
    bar.max = owner.wanted;
    bar.value = owner.heard ?? 0;
    const problem = byId("owner-problem");
    problem.hidden = !owner.problem;
    setText(problem, owner.problem ?? "");
    setText(teach, teaching ? "Cancel" : owner.known ? "Teach it again" : "Teach Nova my voice");
    teach.disabled = !ready && !teaching;
    forget.hidden = !owner.known || teaching;
  }

  const groups = [...form.querySelectorAll(".section")];
  const links = [...byId("settings-nav").children];
  const pick = byId("section-pick");

  function showSection(name) {
    for (const group of groups) group.hidden = group.dataset.section !== name;
    for (const link of links) {
      if (link.dataset.section === name) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    }
    pick.value = name;
    form.closest(".body").scrollTop = 0;
  }

  for (const link of links) link.addEventListener("click", () => showSection(link.dataset.section));
  pick.addEventListener("change", () => showSection(pick.value));
  showSection("general");
  form.addEventListener("submit", (event) => event.preventDefault());
  form.addEventListener("change", (event) => {
    if (fields.includes(event.target)) save(event.target);
  });
  form.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.isComposing) return;
    if (event.target === key) saveKey();
    else if (fields.includes(event.target) && event.target.matches("input:not([type=checkbox], [type=radio])")) save(event.target);
    else return;
    event.preventDefault();
  });
  teach.addEventListener("click", () => app.attempt(app.data.system.owner.heard === null ? "voice_teach" : "voice_teach_cancel"));
  forget.addEventListener("click", async () => {
    const sure = await app.ask("Forget your voice?", "Nova deletes what it learned about your voice and listens to everyone again.", "Forget", true);
    if (sure && (await app.attempt("voice_forget"))) teach.focus();
  });
  keySave.addEventListener("click", saveKey);
  byId("key-get").addEventListener("click", () => app.openLink(KEY_PAGE));
  byId("key-delete").addEventListener("click", async () => {
    const sure = await app.ask("Delete the Gemini key?", "Nova can no longer use Gemini until you add a key again.", "Delete", true);
    if (!sure || !(await app.attempt("clear_api_key"))) return;
    app.data.has_key = false;
    app.settingsChanged();
    key.focus();
  });

  return {
    reveal: (node) => showSection(node.closest(".section").dataset.section),
    draw() {
      drawBrowsers();
      for (const field of fields) {
        const editing = field === document.activeElement && field.matches("input:not([type=checkbox], [type=radio])");
        if (!editing) write(field, app.data.settings[field.name]);
      }
      setText(byId("key-state"), app.data.has_key ? "A key is saved on this PC. Enter another one to replace it." : "Needed for open questions. Commands and files work without it.");
      byId("key-delete").hidden = !app.data.has_key;
      byId("key-get").hidden = app.data.has_key;
      drawSpeech();
      setText(byId("hotkey-name"), app.data.hotkey ?? "");
      byId("hotkey-name").hidden = !app.data.hotkey;
      setText(byId("version"), app.data.version);
      this.drawSystem();
    },
    drawSystem() {
      const { settings, system } = app.data;
      const heard = settings.voice_input ? system.microphone ? `Using ${system.microphone}. ` : "No microphone found. " : "";
      setText(byId("voice_input-note"), `${heard}Speech is recognised on this PC. The sound is never sent anywhere.`);
      drawOwner();
    },
    drawBundles() {
      bundle.draw();
      spoken.draw();
      voiceCheck.draw();
      drawSpeech();
      drawOwner();
    },
  };
}
