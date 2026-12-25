import { call, connected, listen } from "./js/bridge.js";
import { byId, setText } from "./js/dom.js";

const SMALLEST = 92;
const LARGEST = 200;
const SETTLE_BEFORE_ANSWER = 500;
const ENDED = new Set(["done", "failed"]);
const WORDS = {
  looking: "Looking at the screen",
  acting: "Working",
  asking: "Needs your answer",
  paused: "Paused",
  done: "Finished",
  failed: "Could not finish",
};

const panel = byId("panel");
const entry = byId("entry");
const [yes, no, halt] = [byId("yes"), byId("no"), byId("halt")];
let view = null;
let askedAt = 0;
let question = null;
let height = null;
let heardEvent = false;

function showProblem(text) {
  byId("problem").hidden = !text;
  setText(byId("problem"), text ?? "");
}

async function run(command, args) {
  showProblem(null);
  try {
    await call(command, args);
    return true;
  } catch (error) {
    showProblem(error.message);
    return false;
  }
}

async function fit() {
  if (!view) return;
  const wanted = Math.min(LARGEST, Math.max(SMALLEST, Math.ceil(panel.offsetHeight)));
  if (wanted === height) return;
  height = wanted;
  try {
    await call("control_size", { height: wanted });
  } catch {
    height = null;
  }
}

function draw(next) {
  view = next;
  panel.hidden = !view;
  if (!view) {
    entry.value = "";
    question = null;
    height = null;
    showProblem(null);
    return;
  }
  const { task, step, status, guide } = view;
  const asking = status === "asking";
  const words = guide && status === "acting" ? "Your turn" : WORDS[status] ?? "";
  panel.dataset.status = status;
  panel.dataset.guide = String(guide);
  setText(byId("task"), `${words} · ${task}`);
  byId("task").title = task;
  setText(byId("step"), step || words);
  byId("step").title = step;
  setText(halt, ENDED.has(status) ? "Close" : "Stop");
  halt.disabled = false;
  byId("choice").hidden = !asking;
  byId("more").hidden = asking || ENDED.has(status);
  if (asking && question !== step) {
    question = step;
    askedAt = performance.now();
    yes.disabled = false;
    no.disabled = false;
    showProblem(null);
    no.focus();
  } else if (!asking && question !== null) {
    question = null;
    if (!byId("more").hidden) entry.focus();
  }
  fit();
}

async function answer(value) {
  if (performance.now() - askedAt < SETTLE_BEFORE_ANSWER) return;
  yes.disabled = true;
  no.disabled = true;
  if (await run("answer", { yes: value })) return;
  yes.disabled = false;
  no.disabled = false;
  no.focus();
}

async function stop() {
  halt.disabled = true;
  await run("control_stop");
  halt.disabled = false;
}

halt.addEventListener("click", stop);
yes.addEventListener("click", () => answer(true));
no.addEventListener("click", () => answer(false));
byId("more").addEventListener("submit", async (event) => {
  event.preventDefault();
  const text = entry.value.trim();
  if (!text) return;
  entry.value = "";
  if (!(await run("send", { text })) && !entry.value) entry.value = text;
});
entry.addEventListener("keydown", (event) => {
  if (event.key === "Enter" && (event.isComposing || event.keyCode === 229)) event.preventDefault();
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !event.isComposing && view) stop();
});
new ResizeObserver(fit).observe(panel);

async function start() {
  await listen("control", (next) => {
    heardEvent = true;
    draw(next);
  });
  const current = await call("control_state");
  if (!heardEvent) draw(current);
}

if (connected) {
  start().catch((error) => {
    panel.hidden = false;
    setText(byId("step"), "The panel could not start. Press Esc to stop Nova.");
    showProblem(error.message);
  });
}
