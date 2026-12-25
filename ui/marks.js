import { call, connected, listen } from "./js/bridge.js";
import { byId, el } from "./js/dom.js";
import { placeNote, toPage } from "./js/pointing.js";

const SVG = "http://www.w3.org/2000/svg";
const drawing = byId("drawing");
const notes = byId("notes");
let shown = null;
let heardEvent = false;

const CORNER = 8;

function outline(name, box) {
  const rect = document.createElementNS(SVG, "rect");
  rect.setAttribute("class", name);
  for (const [key, value] of Object.entries({ ...box, rx: CORNER })) rect.setAttribute(key, value.toFixed(1));
  return rect;
}

function draw(payload) {
  shown = payload;
  const page = { width: innerWidth, height: innerHeight };
  const placed = (payload?.marks ?? [])
    .map((mark) => ({ note: mark.note?.trim(), box: toPage(mark.area, payload.origin, payload.scale || devicePixelRatio, page) }))
    .filter((mark) => mark.box);
  drawing.replaceChildren(...placed.map(({ box }) => {
    const group = document.createElementNS(SVG, "g");
    group.append(outline("halo", box), outline("line", box));
    return group;
  }));
  const taken = placed.map(({ box }) => box);
  notes.replaceChildren();
  const numbered = placed.length > 1;
  for (const [index, { note, box }] of placed.entries()) {
    if (!note && !numbered) continue;
    const slip = el("p", { class: "note" }, numbered ? el("span", { class: "number" }, String(index + 1)) : null, note ? el("span", {}, note) : null);
    notes.append(slip);
    const spot = placeNote(box, { width: slip.offsetWidth, height: slip.offsetHeight }, page, taken);
    slip.style.transform = `translate(${spot.x}px, ${spot.y}px)`;
    taken.push(spot);
  }
}

async function start() {
  await listen("marks", (payload) => {
    heardEvent = true;
    draw(payload);
  });
  const current = await call("marks_state");
  if (!heardEvent) draw(current);
}

window.addEventListener("resize", () => shown && draw(shown));
if (connected) start().catch((error) => console.error(error.message));
