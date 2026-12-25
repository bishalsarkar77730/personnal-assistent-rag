import { byId, el, icon, setText, syncList } from "./dom.js";

const WORDS = { allow: "Allow", ask: "Ask", block: "Never" };

const ACTIONS = [
  ["power", "Shut down, restart or sleep"],
  ["close", "Close apps"],
  ["send", "Send messages, posts and emails, or make calls"],
  ["delete", "Delete or overwrite something"],
];

const GUARDED = [
  ["install", "Install or remove programs"],
  ["command", "Type commands into a terminal"],
  ["buy", "Buy, pay or order"],
  ["account", "Sign in or out, or change permissions and security settings"],
];

const DEFAULTS = {
  power: "ask",
  close: "allow",
  send: "ask",
  delete: "ask",
  install: "ask",
  command: "ask",
  buy: "ask",
  account: "ask",
};

const folderKey = (path) => `${path.toLowerCase().replaceAll("/", "\\").replace(/\\+$/, "")}\\`;

export function createGuardrails(app) {
  const rules = () => app.data.settings.guardrails;
  const save = (change) => app.saveSetting("guardrails", (current) => ({ ...current, ...change(current) }));

  function choiceRow([name, text], values) {
    const id = `guard-${name}`;
    const problem = el("p", { class: "problem", role: "alert", hidden: true });
    const options = values.map((value) => el("label", {},
      el("input", { type: "radio", name: id, value, onchange: () => choose(name, value, problem) }), WORDS[value]));
    return el("div", { class: "row choice", role: "radiogroup", "aria-labelledby": id },
      el("p", { id }, text), el("div", { class: "segments" }, ...options), problem);
  }

  async function choose(name, value, problem) {
    problem.hidden = true;
    try {
      await save(() => ({ [name]: value }));
      app.announce("Saved");
    } catch (error) {
      setText(problem, `Not saved. ${error.message}`);
      problem.hidden = false;
      drawChoices();
    }
  }

  function drawChoices() {
    for (const name of Object.keys(DEFAULTS)) {
      const radio = document.querySelector(`input[name="guard-${name}"][value="${rules()[name]}"]`);
      if (radio) radio.checked = true;
    }
  }

  function createList(name, list, problem, fallback) {
    async function change(update, done) {
      problem.hidden = true;
      try {
        await save((current) => ({ [name]: update(current[name]) }));
        app.announce(done);
        return true;
      } catch (error) {
        say(`Not saved. ${error.message}`);
        return false;
      }
    }

    function say(text) {
      setText(problem, text);
      problem.hidden = false;
    }

    async function remove(entry) {
      await change((entries) => entries.filter((other) => other !== entry), `${entry} removed`);
      if (list.hidden && document.activeElement === document.body) fallback.focus();
    }

    const row = (entry) => el("li", {},
      el("span", { class: "what" }, entry),
      el("button", { type: "button", class: "icon-button", "aria-label": `Remove ${entry}`, title: "Remove", onclick: () => remove(entry) }, icon("close")));

    return {
      say,
      clear: () => { problem.hidden = true; },
      add: (entry) => change((entries) => [...entries, entry], `${entry} added`),
      draw() {
        syncList(list, rules()[name], (entry) => entry, row, () => {});
        list.hidden = !list.children.length;
      },
    };
  }

  const appEntry = byId("guard-app");
  const appAdd = byId("guard-app-add");
  const folderAdd = byId("guard-folder-add");
  const apps = createList("apps", byId("guard-apps"), byId("guard-apps-problem"), appEntry);
  const folders = createList("folders", byId("guard-folders"), byId("guard-folders-problem"), folderAdd);

  async function addApp() {
    const typed = appEntry.value.trim();
    apps.clear();
    appEntry.focus();
    if (!typed) return;
    const same = (other) => other.toLowerCase() === typed.toLowerCase();
    if (rules().apps.some(same)) {
      apps.say(`${typed} is already on the list.`);
      return;
    }
    if (await apps.add(app.data.app_names.find(same) ?? typed)) appEntry.value = "";
  }

  async function addFolder() {
    folders.clear();
    folderAdd.disabled = true;
    try {
      const path = await app.call("pick_folder");
      const covering = path && rules().folders.find((folder) => folderKey(path).startsWith(folderKey(folder)));
      if (covering) folders.say(covering === path ? `${path} is already on the list.` : `${path} is already covered by ${covering}.`);
      else if (path) await folders.add(path);
    } catch (error) {
      folders.say(error.message);
    }
    folderAdd.disabled = false;
    folderAdd.focus();
  }

  async function restore() {
    if (Object.entries(DEFAULTS).every(([name, value]) => rules()[name] === value)) {
      app.notice("info", "These choices are already the defaults.");
      return;
    }
    const sure = await app.ask("Restore the default choices?", "Closing apps is allowed and everything else asks you first. Your lists of apps and folders stay as they are.", "Restore");
    if (!sure) return;
    try {
      await save(() => DEFAULTS);
      app.announce("Default choices restored");
    } catch (error) {
      app.notice("error", `Not saved. ${error.message}`);
    }
  }

  byId("guard-choices").append(...ACTIONS.map((action) => choiceRow(action, ["allow", "ask", "block"])));
  byId("guard-fixed").append(...GUARDED.map((action) => choiceRow(action, ["ask", "block"])));
  byId("guard-restore").addEventListener("click", restore);
  appAdd.addEventListener("click", addApp);
  folderAdd.addEventListener("click", addFolder);
  appEntry.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.isComposing) return;
    event.preventDefault();
    addApp();
  });

  return {
    draw() {
      drawChoices();
      apps.draw();
      folders.draw();
      const listed = new Set(rules().apps.map((name) => name.toLowerCase()));
      byId("guard-app-names").replaceChildren(...app.data.app_names
        .filter((name) => !listed.has(name.toLowerCase()))
        .map((name) => el("option", { value: name })));
    },
  };
}
