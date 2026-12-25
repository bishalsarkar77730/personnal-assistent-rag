import { createCore } from "./core.js";
import { byId } from "./dom.js";

const TALL_ENOUGH = 640;
const LINGER = 900;
const START = 1600;
const VOICE = new Set(["listening", "speaking"]);

export function createPresence(app) {
  const talk = byId("talk");
  const presence = byId("presence");
  const box = byId("core-box");
  const scroll = byId("scroll");
  const label = byId("state-text");
  const slots = { empty: byId("stage"), strip: byId("strip"), open: byId("band") };
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const core = createCore(byId("core"), { assemble: true });
  let stage = "empty";
  let closing = null;

  byId("app").dataset.starting = "true";
  setTimeout(() => delete byId("app").dataset.starting, START);

  function wanted() {
    if (app.conversation.empty()) return "empty";
    if (innerHeight <= TALL_ENOUGH) return "strip";
    if (stage === "open") return app.data.state === "idle" ? "strip" : "open";
    return VOICE.has(app.data.state) && app.conversation.following() ? "open" : "strip";
  }

  function move(next) {
    clearTimeout(closing);
    closing = null;
    if (next === stage) return;
    const from = box.getBoundingClientRect();
    const edge = scroll.getBoundingClientRect().top;
    const reading = !app.conversation.empty() && !app.conversation.following();
    const at = scroll.scrollTop;
    stage = next;
    talk.dataset.stage = next;
    slots.open.hidden = next !== "open";
    slots[next].append(presence);
    if (reading) scroll.scrollTop = at + scroll.getBoundingClientRect().top - edge;
    const to = box.getBoundingClientRect();
    if (still.matches || document.hidden || !from.width || !to.width) return;
    box.animate(
      [{ transform: `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${from.width / to.width})` }, { transform: "none" }],
      { duration: 320, easing: "cubic-bezier(0.2, 0.7, 0.2, 1)" },
    );
  }

  function place() {
    const next = wanted();
    if (stage === "open" && next === "strip" && innerHeight > TALL_ENOUGH) closing ??= setTimeout(() => move(wanted()), LINGER);
    else move(next);
  }

  window.addEventListener("resize", place);

  return {
    draw() {
      core.state(app.data.state);
      core.pause(app.data.system.gaming);
      place();
    },
    level: core.level,
    moving: core.moving,
    say(text) {
      if (label.textContent === text) return;
      label.textContent = text;
      if (still.matches || document.hidden || app.data?.system.gaming) return;
      label.animate([{ clipPath: "inset(0 100% 0 0)" }, { clipPath: "inset(0)" }], { duration: 260, easing: `steps(${Math.max(4, text.length)})` });
    },
  };
}
