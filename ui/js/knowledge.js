import { byId, el, setText } from "./dom.js";
import { createBundle } from "./bundle.js";
import { count, percent, plural } from "./format.js";

const KINDS = ["Chat", "Commands", "Questions"];

export function createKnowledge(app) {
  const bundle = createBundle(app, "search", byId("search-bundle"), {
    title: "Search files",
    label: "Search download",
    remove: "Remove the search files",
    removeTitle: "Remove search by meaning?",
  });

  const status = el("p", { class: "note" });
  const bar = el("progress", { max: 1, value: 0, "aria-label": "Training" });
  const problem = el("p", { class: "problem", role: "alert" });
  const figures = el("dl", { class: "figures" });
  const start = el("button", { type: "button", class: "outline", onclick: () => run("train", start) }, "Start training");
  const stop = el("button", { type: "button", class: "outline", onclick: () => run("stop_training", stop) }, "Stop training");
  byId("training").append(
    el("div", { class: "row-text" }, el("p", { class: "label" }, "Training"), status, bar, figures, problem),
    el("div", { class: "actions" }, start, stop),
  );

  async function run(command, button) {
    button.disabled = true;
    await app.attempt(command);
    button.disabled = false;
  }

  function choose(folder, button) {
    return async () => {
      button.disabled = true;
      await app.attempt("add_knowledge", { folder });
      button.disabled = false;
    };
  }

  const [files, folder] = [byId("add-files"), byId("add-folder")];
  files.addEventListener("click", choose(false, files));
  folder.addEventListener("click", choose(true, folder));

  function drawTraining() {
    const { running, epoch, epochs, train_loss, val_loss, val_accuracy, experts, trained_accuracy, error } = app.data.training;
    const measured = running && epoch > 0;
    setText(status, running
      ? epochs ? `Training, round ${epoch} of ${epochs}` : "Preparing the examples"
      : trained_accuracy === null
        ? "Not trained yet."
        : `Trained. It sorted ${percent(trained_accuracy * 100)} of the requests it had not seen correctly.`);
    bar.hidden = !running;
    bar.value = epochs ? epoch / epochs : 0;
    figures.hidden = !measured;
    if (measured) {
      const rows = [
        ["Correct on unseen requests", percent(val_accuracy * 100)],
        ["Error while learning", train_loss.toFixed(3)],
        ["Error on unseen requests", val_loss.toFixed(3)],
        ["Weight given to each kind", KINDS.map((kind, index) => `${kind} ${percent(experts[index])}`).join(" · ")],
      ];
      figures.replaceChildren(...rows.map(([name, value]) => el("div", {}, el("dt", {}, name), el("dd", {}, value))));
    }
    problem.hidden = !error;
    setText(problem, error ?? "");
    start.hidden = running;
    stop.hidden = !running;
    setText(start, trained_accuracy === null ? "Start training" : "Train again");
  }

  function drawCounts() {
    const { files: total, chunks, embedded, memories } = app.data.knowledge;
    const searchable = app.data.bundles.some((item) => item.name === "search" && item.installed);
    const progress = searchable && embedded < chunks ? ` ${count(embedded)} are ready for search by meaning so far.` : "";
    setText(byId("files-count"), total ? `${plural(total, "file", "files")}, split into ${plural(chunks, "passage", "passages")}.${progress}` : "No files added yet.");
    setText(byId("memories-count"), memories ? `${plural(memories, "memory", "memories")} saved. Ask “kya yaad hai?” to hear them, or say “forget …” to remove one.` : "Nothing yet. Teach it as you go, like “always use the app for music”, and it keeps that.");
  }

  return {
    drawBundles() {
      bundle.draw();
      drawCounts();
    },
    drawCounts,
    drawTraining,
  };
}
