import { call } from "./bridge.js";
import { byId, el, icon, setText, syncList } from "./dom.js";
import { count, plural } from "./format.js";

export function createLearned(app) {
  const problem = byId("learned-problem");
  const name = byId("routine-name");
  const steps = byId("routine-steps");
  const add = byId("routine-add");
  let loading = null;

  function say(text) {
    setText(problem, text ?? "");
    problem.hidden = !text;
  }

  async function act(command, args, done) {
    say(null);
    try {
      await call(command, args);
      app.announce(done);
      await refresh();
      return true;
    } catch (error) {
      say(error.message);
      return false;
    }
  }

  const remove = (label, run) => el("button", { type: "button", class: "icon-button", "aria-label": `Remove ${label}`, title: "Remove", onclick: run }, icon("close"));

  const entry = (title, detail, label, run) => el("li", {},
    el("span", { class: "what" }, el("span", { class: "title" }, title), detail ? el("span", { class: "when" }, detail) : null),
    remove(label, run));

  function fill(id, items, keyOf, create) {
    const list = byId(id);
    syncList(list, items, keyOf, create, () => {});
    list.hidden = !items.length;
    byId(`${id}-none`).hidden = Boolean(items.length);
  }

  function draw(learned) {
    const { usage } = learned;
    setText(byId("usage-today"), `Today: ${plural(usage.ai_today, "AI call", "AI calls")}. ${plural(usage.on_pc_today, "request", "requests")} done on this PC without the AI, ${count(usage.learned_today)} of them from what Nova learned.`);
    setText(byId("usage-total"), `Since the start: ${plural(usage.ai_total, "AI call", "AI calls")}, ${count(usage.on_pc_total)} done without the AI, ${count(usage.learned_total)} from what it learned.`);
    fill("learned-memories", learned.memories, (memory) => `m:${memory}`, (memory) =>
      entry(memory, null, memory, () => act("forget_learned", { kind: "memory", key: memory }, "Forgotten")));
    fill("learned-shortcuts", learned.shortcuts, (item) => `s:${item.phrase}:${item.does}:${item.ready}`, (item) =>
      entry(`“${item.phrase}”`, item.ready ? `Nova ${item.does}, without asking the AI.` : `Seen once: ${item.does}. Used without the AI after it means the same a second time.`, item.phrase,
        () => act("forget_learned", { kind: "shortcut", key: item.phrase }, "Shortcut removed")));
    fill("learned-tasks", learned.screen_tasks, (item) => `t:${item.phrase}:${item.steps.length}`, (item) =>
      entry(`“${item.phrase}”`, `${plural(item.steps.length, "step", "steps")}: ${item.steps.join(" → ")}`, item.phrase,
        () => act("forget_learned", { kind: "screen_task", key: item.phrase }, "Screen task removed")));
    fill("learned-routines", learned.routines, (item) => `r:${item.name}:${item.steps.join("|")}`, (item) =>
      entry(`“${item.name}”`, item.steps.join(" → "), item.name, () => act("delete_routine", { name: item.name }, "Routine removed")));
  }

  function refresh() {
    loading ??= call("learned").then(draw, (error) => say(error.message)).finally(() => { loading = null; });
    return loading;
  }

  async function save() {
    const list = steps.value.split(/[,\n;]+/).map((step) => step.trim()).filter(Boolean);
    if (!name.value.trim() || !list.length) {
      say("Give the routine a name and at least one step.");
      return;
    }
    add.disabled = true;
    const saved = await act("save_routine", { name: name.value.trim(), steps: list }, "Routine saved");
    add.disabled = false;
    if (saved) {
      name.value = "";
      steps.value = "";
      name.focus();
    }
  }

  add.addEventListener("click", save);
  for (const field of [name, steps]) {
    field.addEventListener("keydown", (event) => {
      if (event.key !== "Enter") return;
      event.preventDefault();
      save();
    });
  }

  return { refresh };
}
