import { call, connected, listen } from "./js/bridge.js";
import { createCore } from "./js/core.js";

const MOODS = { listening: "Listening", thinking: "Thinking", searching: "Searching the web", speaking: "Nova" };
const mood = document.getElementById("mood");
const text = document.getElementById("text");
const core = createCore(document.getElementById("core"), { points: 9000, assemble: true });
let heardEvent = false;

function draw(moment) {
  const active = moment.state in MOODS;
  document.body.classList.toggle("away", !active);
  core.state(moment.state);
  if (!active) {
    core.level(0);
    return;
  }
  mood.textContent = MOODS[moment.state];
  text.textContent = moment.text;
}

async function start() {
  await listen("orb", (moment) => {
    heardEvent = true;
    draw(moment);
  });
  await listen("level", (level) => core.level(level));
  const current = await call("orb_state");
  if (!heardEvent) draw(current);
}

if (connected) start().catch((error) => console.error(error.message));
