import { byId, setText } from "./dom.js";

const BUSY = new Set(["thinking", "searching", "speaking"]);
const WORDS = {
  thinking: "Thinking",
  searching: "Searching the web",
  listening: "Listening",
  speaking: "Speaking",
};

export function createComposer(app) {
  const frame = byId("app");
  const form = byId("composer");
  const entry = byId("entry");
  const stop = byId("stop");
  const send = byId("send");
  const mic = byId("mic");
  const confirm = byId("confirm");
  let recall = null;
  let confirmShown = null;
  let tabbed = false;

  const paused = () => app.data.system.gaming && app.data.settings.pause_while_gaming;
  const busy = () => BUSY.has(app.data.state) || app.conversation.streaming();

  function draw() {
    const { state, settings, system } = app.data;
    const active = state !== "idle";
    const listening = settings.voice_input && !paused();
    const deaf = listening && !system.microphone;
    const words = WORDS[state] ?? (paused() ? "Paused for your game" : deaf ? "No microphone found" : "Ready");
    app.presence.say(words);
    setText(byId("side-state"), words);
    byId("side-status").title = words;
    entry.placeholder = listening && !deaf ? "Say “Hey Nova”, or type" : "Ask, or say what to do";
    byId("state").title = settings.voice_input && system.microphone ? `Microphone: ${system.microphone}` : "";
    frame.dataset.active = String(active);
    frame.dataset.working = String(state === "thinking" || state === "searching");
    frame.dataset.still = String(system.gaming || document.hidden);

    stop.hidden = !busy();
    send.disabled = !entry.value.trim();
    send.hidden = !stop.hidden && send.disabled;
    setText(byId("hint"), busy() ? "Esc to stop" : "Enter to send, Shift + Enter for a new line");
    byId("hint").classList.toggle("away", !busy() && !entry.value && !(tabbed && document.activeElement === entry));

    mic.setAttribute("aria-pressed", String(settings.voice_input));
    mic.title = settings.voice_input ? "Turn the microphone off" : "Turn the microphone on";
    byId("mic-shape").setAttribute("href", settings.voice_input ? "#i-mic" : "#i-mic-off");
    app.presence.draw();
    drawConfirm();
  }

  function drawConfirm() {
    const pending = app.data.pending_confirm;
    const text = pending?.text ?? null;
    if (text === confirmShown) return;
    const hadFocus = confirm.contains(document.activeElement);
    confirmShown = text;
    confirm.hidden = !text;
    setText(byId("confirm-text"), text ?? "");
    for (const id of ["confirm-yes", "confirm-no"]) byId(id).disabled = false;
    if (text) app.announce(`${text} Answer yes or no.`);
    else if (hadFocus) entry.focus();
  }

  async function answer(yes) {
    for (const id of ["confirm-yes", "confirm-no"]) byId(id).disabled = true;
    try {
      await app.call("answer", { yes });
      app.data.pending_confirm = null;
      drawConfirm();
    } catch (error) {
      for (const id of ["confirm-yes", "confirm-no"]) byId(id).disabled = false;
      app.notice("error", error.message);
    }
  }

  async function submit() {
    const text = entry.value.trim();
    if (!text) return;
    entry.value = "";
    recall = null;
    draw();
    if (!(await app.send(text)) && !entry.value) {
      entry.value = text;
      draw();
    }
  }

  function step(direction) {
    const said = app.conversation.said();
    if (!recall) {
      if (entry.value || direction > 0 || !said.length) return false;
      recall = { at: said.length };
    } else if (entry.value !== recall.text) {
      recall = null;
      return false;
    }
    const at = recall.at + direction;
    if (at < 0) return true;
    entry.value = said[at] ?? "";
    recall = at < said.length ? { at, text: said[at] } : null;
    entry.setSelectionRange(entry.value.length, entry.value.length);
    draw();
    return true;
  }

  entry.addEventListener("keydown", (event) => {
    if (event.isComposing || event.keyCode === 229) return;
    const plain = !event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey;
    if (event.key === "Enter" && plain) {
      event.preventDefault();
      submit();
    } else if ((event.key === "ArrowUp" || event.key === "ArrowDown") && plain) {
      if (step(event.key === "ArrowUp" ? -1 : 1)) event.preventDefault();
    }
  });
  entry.addEventListener("input", draw);
  entry.addEventListener("focus", draw);
  entry.addEventListener("blur", draw);
  document.addEventListener("keydown", (event) => { tabbed = event.key === "Tab"; }, true);
  document.addEventListener("pointerdown", () => { tabbed = false; }, true);
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    submit();
    entry.focus();
  });

  const halt = () => app.attempt("stop");
  stop.addEventListener("click", () => {
    halt();
    entry.focus();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !event.isComposing && busy() && !document.querySelector("dialog[open]")) halt();
  });

  mic.addEventListener("click", async () => {
    const turningOn = !app.data.settings.voice_input;
    const voice = app.data.bundles.find((bundle) => bundle.name === "voice");
    if (turningOn && voice && !voice.installed) {
      const text = voice.progress === null ? "Listening needs a one-time download first." : "The speech download is still running.";
      app.notice("info", text, { label: "Show in Settings", run: () => app.openSettings("voice-title") });
      return;
    }
    try {
      await app.saveSetting("voice_input", turningOn);
    } catch (error) {
      app.notice("error", error.message);
    }
  });
  byId("confirm-yes").addEventListener("click", () => answer(true));
  byId("confirm-no").addEventListener("click", () => answer(false));

  return { draw, focus: () => entry.focus() };
}
