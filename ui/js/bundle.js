import { el, setText } from "./dom.js";
import { percent, size } from "./format.js";

export function createBundle(app, name, root, copy) {
  const status = el("p", { class: "note" });
  const bar = el("progress", { max: 1, value: 0, "aria-label": copy.label });
  const problem = el("p", { class: "problem", role: "alert" });
  const install = el("button", { type: "button", class: "outline", onclick: () => run("install_bundle", install) }, "Download");
  const remove = el("button", { type: "button", class: "outline", onclick: confirmRemoval }, "Remove");
  root.append(
    el("div", { class: "row-text" }, el("p", { class: "label" }, copy.title), status, bar, problem),
    el("div", { class: "actions" }, install, remove),
  );
  remove.setAttribute("aria-label", copy.remove);

  const find = () => app.data.bundles.find((bundle) => bundle.name === name);

  async function run(command, button) {
    button.disabled = true;
    await app.attempt(command, { name });
    button.disabled = false;
  }

  async function confirmRemoval() {
    const bundle = find();
    if (await app.ask(copy.removeTitle, `This frees ${size(bundle.bytes)}. You can download it again later.`, "Remove", true)) run("remove_bundle", remove);
  }

  return {
    draw() {
      const bundle = find();
      root.hidden = !bundle;
      if (!bundle) return;
      const running = bundle.progress !== null;
      const amount = size(bundle.bytes);
      setText(status, running
        ? `Downloading, ${percent(bundle.progress * 100)} of ${amount}`
        : bundle.installed ? `Installed. It takes up ${amount}.` : `Not installed. The download is ${amount}.`);
      bar.hidden = !running;
      bar.value = bundle.progress ?? 0;
      problem.hidden = !bundle.error || running;
      setText(problem, bundle.error ?? "");
      install.hidden = bundle.installed || running;
      setText(install, bundle.error ? "Try again" : "Download");
      remove.hidden = !bundle.installed || running;
    },
  };
}
