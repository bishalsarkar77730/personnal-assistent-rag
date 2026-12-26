import { call, connected, listen } from "./js/bridge.js";
import { byId, setText } from "./js/dom.js";

const stop = byId("stop");

function draw(phone) {
  if (!phone) return;
  setText(byId("who"), `${phone} sees and controls this screen`);
  byId("who").title = phone;
}

stop.addEventListener("click", async () => {
  stop.disabled = true;
  try {
    await call("watched_stop");
  } catch (error) {
    setText(byId("who"), error.message);
  }
  stop.disabled = false;
});

if (connected) {
  await listen("watched", draw);
  draw(await call("watched_state"));
}
