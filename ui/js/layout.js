import { byId } from "./dom.js";

const PAGES = ["talk", "knowledge", "settings"];

export function createLayout(onChange) {
  const app = byId("app");
  const tabs = [...document.querySelectorAll(".tabs button")];
  let view = null;

  function open(name) {
    if (view === name) return;
    view = name;
    app.dataset.view = name;
    for (const page of PAGES) byId(page).hidden = page !== name;
    for (const tab of tabs) {
      if (tab.dataset.view === name) tab.setAttribute("aria-current", "page");
      else tab.removeAttribute("aria-current");
    }
    onChange(name);
  }

  for (const tab of tabs) tab.addEventListener("click", () => open(tab.dataset.view));

  return { open, isShown: (name) => view === name };
}
