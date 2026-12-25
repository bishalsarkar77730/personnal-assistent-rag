import { byId, el, icon, setText } from "./dom.js";
import { size } from "./format.js";

export function createStorage(app) {
  const change = byId("storage-change");
  const usual = byId("storage-usual");
  const status = byId("storage-status");
  const problem = byId("storage-problem");

  function say(text) {
    status.hidden = !text;
    setText(status, text);
  }

  function complain(text) {
    problem.hidden = !text;
    setText(problem, text);
  }

  function hold(on) {
    change.disabled = on;
    usual.disabled = on;
  }

  async function move(folder) {
    const place = folder ?? "drive C";
    const sure = await app.ask("Move Nova’s data?", `Everything moves to ${place}. Nova closes, copies it, and opens again by itself. This conversation is cleared.`, "Move and restart");
    if (!sure) return;
    say("Closing Nova to move your data");
    if (await app.call("move_data", { folder, adopt: false })) return;
    say("");
    const use = await app.ask("Use the data that is already there?", `${place} already holds data from Nova. Nova can switch to it. What you have now stays where it is and is not merged.`, "Switch and restart");
    if (!use) return;
    say("Closing Nova to switch folders");
    await app.call("move_data", { folder, adopt: true });
  }

  async function attempt(choose) {
    complain("");
    hold(true);
    try {
      const folder = await choose();
      if (folder !== undefined) await move(folder);
    } catch (error) {
      say("");
      complain(error.message);
    }
    hold(false);
  }

  change.addEventListener("click", () => attempt(async () => (await app.call("pick_folder")) ?? undefined));
  usual.addEventListener("click", () => attempt(() => null));
  byId("knowledge-storage").addEventListener("click", () => app.openSettings("storage-change"));

  function draw() {
    const { folder, usual: atHome, bytes, free, missing, moved, problem: failed } = app.data.storage;
    setText(byId("storage-folder"), folder);
    setText(byId("knowledge-folder"), folder);
    setText(byId("storage-size"), `${size(bytes)} used, ${size(free)} free on this drive`);
    usual.hidden = atHome;
    const notice = byId("storage-missing");
    notice.hidden = !missing;
    notice.replaceChildren(icon("alert"), el("p", {}, missing ? `${missing} was not found, so Nova started with a separate folder on drive C. Connect that drive and restart Nova to get your data back.` : ""));
    if (moved) app.notice("info", `Nova now keeps its data in ${folder}.`);
    if (failed) app.notice("error", `The data was not moved and is still in ${folder}. ${failed}`);
    if (missing && !draw.told) app.notice("error", `${missing} was not found. Connect that drive and restart Nova to get your data back.`);
    draw.told = true;
  }

  return {
    draw,
    async refresh() {
      try {
        app.data.storage = { ...(await app.call("storage")), moved: false, problem: null };
        draw();
      } catch (error) {
        complain(error.message);
      }
    },
  };
}
