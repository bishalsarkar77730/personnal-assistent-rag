import { call, connected, listen } from "./js/bridge.js";
import { byId } from "./js/dom.js";

const address = byId("address");
const bar = byId("bar");
let page = "";

function showPage() {
  address.classList.remove("failed");
  address.value = page;
  address.title = "";
}

function fail(text) {
  address.classList.add("failed");
  address.value = text;
  address.title = text;
  byId("status").textContent = text;
}

async function run(command, args) {
  if (address.classList.contains("failed")) showPage();
  try {
    await call(command, args);
    return true;
  } catch (error) {
    fail(error.message);
    return false;
  }
}

function update({ url, title, loading }) {
  page = url ?? "";
  bar.dataset.loading = String(Boolean(loading));
  bar.setAttribute("aria-busy", String(Boolean(loading)));
  document.title = title ? `${title} - Nova` : "Nova browser";
  if (document.activeElement !== address) showPage();
}

for (const button of document.querySelectorAll("[data-nav]")) {
  button.addEventListener("click", () => run("browser_nav", { action: button.dataset.nav }));
}
for (const button of document.querySelectorAll("[data-media]")) {
  button.addEventListener("click", () => run("media", { key: button.dataset.media }));
}
byId("go").addEventListener("submit", async (event) => {
  event.preventDefault();
  const text = address.value.trim();
  if (text && (await run("browser_go", { text }))) address.blur();
});
address.addEventListener("focus", () => {
  if (address.classList.contains("failed")) showPage();
  address.select();
});
address.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || event.isComposing) return;
  showPage();
  address.select();
});

if (connected) listen("browser", update).catch((error) => fail(error.message));
else fail("This page only works inside the Nova app.");
