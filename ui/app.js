import { byId, el, icon } from "./js/dom.js";
import { call, connected, listen } from "./js/bridge.js";
import { createLayout } from "./js/layout.js";
import { createConversation } from "./js/conversation.js";
import { createComposer } from "./js/composer.js";
import { createStorage } from "./js/storage.js";
import { createKnowledge } from "./js/knowledge.js";
import { createLearned } from "./js/learned.js";
import { createSettings } from "./js/settings.js";
import { createGuardrails } from "./js/guardrails.js";
import { createPhones } from "./js/phones.js";
import { createPresence } from "./js/presence.js";
import { createTelemetry } from "./js/telemetry.js";

const INFO_STAYS = 7000;

const app = {
  data: null,
  call,

  async attempt(command, args) {
    try {
      await call(command, args);
      return true;
    } catch (error) {
      app.notice("error", error.message);
      return false;
    }
  },

  async send(text) {
    app.dismiss("error");
    return app.attempt("send", { text });
  },

  saving: Promise.resolve(),
  unsaved: 0,
  saveSetting(name, value) {
    app.unsaved += 1;
    const work = app.saving.catch(() => {}).then(async () => {
      try {
        const current = app.data.settings;
        const settings = { ...current, [name]: typeof value === "function" ? value(current[name]) : value };
        await call("save_settings", { settings });
        app.data.settings = settings;
      } finally {
        app.unsaved -= 1;
        app.settingsChanged();
      }
    });
    app.saving = work;
    return work;
  },

  settingsChanged() {
    if (app.unsaved) return;
    app.settings.draw();
    app.guardrails.draw();
    app.phones.draw();
    app.composer.draw();
    app.conversation.refresh();
    app.telemetry.draw();
  },

  async openLink(url) {
    try {
      await call("open_link", { url });
    } catch {
      await app.attempt("browser_go", { text: url });
    }
  },

  openSettings(target) {
    app.layout.open("settings");
    const node = byId(target);
    app.settings.reveal(node);
    node.scrollIntoView({ block: "center" });
    node.focus({ preventScroll: true });
  },

  announce(text) {
    byId("live").textContent = text;
  },

  dismiss(level) {
    for (const note of byId("notices").querySelectorAll(`.${level}`)) note.remove();
  },

  notice(level, text, action) {
    app.dismiss("info");
    app.dismiss("error");
    const note = el("div", { class: `notice ${level}` },
      el("p", {}, text),
      action ? el("button", { type: "button", class: "outline", onclick: () => { note.remove(); action.run(); } }, action.label) : null,
      el("button", { type: "button", class: "icon-button", "aria-label": "Dismiss", title: "Dismiss", onclick: () => note.remove() }, icon("close")));
    byId("notices").append(note);
    byId(level === "error" ? "alerts" : "live").textContent = text;
    if (level === "info" && !action) setTimeout(() => note.remove(), INFO_STAYS);
  },

  ask(title, body, action, danger = false) {
    const dialog = byId("ask");
    byId("ask-title").textContent = title;
    byId("ask-body").textContent = body;
    byId("ask-yes").textContent = action;
    byId("ask-yes").classList.toggle("danger", danger);
    dialog.returnValue = "no";
    dialog.showModal();
    return new Promise((resolve) => {
      dialog.addEventListener("close", () => resolve(dialog.returnValue === "yes"), { once: true });
    });
  },
};

const handlers = {
  message: ({ message }) => app.conversation.add(message),
  delta: ({ id, text }) => app.conversation.delta(id, text),
  restart: ({ id }) => app.conversation.restart(id),
  done: ({ message }) => app.conversation.done(message),
  cleared: () => app.conversation.reset(),
  state: ({ state }) => { app.data.state = state; },
  confirm: ({ confirm }) => {
    app.data.pending_confirm = confirm;
    if (confirm && !app.layout.isShown("talk")) app.layout.open("talk");
  },
  notice: ({ level, text }) => app.notice(level, text),
  system: ({ system }) => {
    app.data.system = system;
    app.settings.drawSystem();
    app.telemetry.draw();
  },
  bundles: ({ bundles }) => {
    app.data.bundles = bundles;
    app.knowledge.drawBundles();
    app.settings.drawBundles();
  },
  training: ({ training }) => {
    app.data.training = training;
    app.knowledge.drawTraining();
  },
  knowledge: ({ knowledge }) => {
    app.data.knowledge = knowledge;
    app.knowledge.drawCounts();
    app.learned?.refresh();
  },
  settings: ({ settings, has_key }) => {
    Object.assign(app.data, { settings, has_key });
    app.settingsChanged();
  },
  phones: ({ phones }) => {
    app.data.phones = phones;
    app.phones.draw();
    app.telemetry.draw();
  },
};

const CHANGES_COMPOSER = new Set(["message", "done", "restart", "cleared", "state", "confirm", "system"]);

function receive(event) {
  if (event?.type === "level") {
    app.presence.level(event.level);
    return;
  }
  if (!app.data || !handlers[event?.type]) return;
  handlers[event.type](event);
  if (CHANGES_COMPOSER.has(event.type)) app.composer.draw();
}

function drawEverything() {
  app.settings.draw();
  app.guardrails.draw();
  app.settings.drawBundles();
  app.knowledge.drawBundles();
  app.knowledge.drawTraining();
  app.storage.draw();
  app.conversation.load(app.data.messages);
  app.data.messages = [];
  app.composer.draw();
  app.phones.draw();
  app.telemetry.draw();
}

async function start() {
  app.presence ??= createPresence(app);
  app.layout ??= createLayout((view) => {
    if (view !== "talk") app.storage?.refresh();
    if (view === "knowledge") app.learned?.refresh();
    app.phones?.shown();
  });
  app.layout.open("talk");
  if (!connected) {
    app.presence.say("Not connected");
    byId("side-state").textContent = "Not connected";
    app.notice("error", "This page only works inside the Nova app.");
    return;
  }
  app.presence.say("Starting");
  byId("side-state").textContent = "Starting";
  try {
    if (!app.listening) app.listening = await listen("nova", receive);
    app.data = await call("snapshot");
  } catch (error) {
    app.presence.say("Not started");
    byId("side-state").textContent = "Not started";
    app.notice("error", `Nova could not start. ${error.message}`, { label: "Try again", run: start });
    return;
  }
  app.conversation = createConversation(app);
  app.composer = createComposer(app);
  app.storage = createStorage(app);
  app.knowledge = createKnowledge(app);
  app.learned = createLearned(app);
  app.settings = createSettings(app);
  app.telemetry = createTelemetry(app);
  app.guardrails = createGuardrails(app);
  app.phones = createPhones(app);
  app.composer.focus();
  drawEverything();
}

document.addEventListener("visibilitychange", () => app.composer?.draw());
window.addEventListener("focus", () => {
  if (document.activeElement === document.body && app.layout?.isShown("talk")) app.composer?.focus();
});
start();
