import { byId, el, icon, setText, syncList } from "./dom.js";
import { lastSeen, timeLeft } from "./format.js";

const USUAL_PORT = 47600;
const SETTLE_BEFORE_ANSWER = 1100;
const TIME_TO_JOIN = 8000;

const PROBLEMS = {
  firewall: {
    text: "Windows Firewall is keeping phones out. Try again, and choose Yes when Windows asks for permission.",
    retry: true,
  },
  port: {
    text: "Other programs are using every connection Nova can listen on. Close programs you do not need or restart this PC, then try again.",
    retry: true,
  },
  key: {
    text: "Windows did not let Nova use its password store, Credential Manager, where the key that protects the phone connection is kept. No phone can connect until it does. Try again, and restart this PC if this comes back.",
    retry: true,
  },
  no_network: {
    text: "This PC is not on a network. Join the Wi-Fi your phone uses, or plug in a network cable. Phones can connect as soon as it is back.",
    retry: false,
  },
};

export function createPhones(app) {
  const access = byId("phone_access");
  const refusal = byId("phone_access-problem");
  const add = byId("phone-add");
  const cancel = byId("phone-cancel");
  const list = byId("phones");
  let switching = false;
  let ticking = null;

  function drawSwitch() {
    if (!switching) access.checked = app.data.settings.phone_access;
    access.setAttribute("aria-disabled", String(switching));
    byId("phone-note").classList.toggle("away", switching);
    byId("phone-wait").classList.toggle("away", !switching);
  }

  async function setAccess(wanted) {
    if (switching) return false;
    switching = true;
    refusal.hidden = true;
    access.checked = wanted;
    drawSwitch();
    if (wanted) app.announce(byId("phone-wait").textContent);
    let failure = null;
    try {
      await app.saveSetting("phone_access", wanted);
      app.announce(wanted ? "Phones can connect" : "Phones can no longer connect");
    } catch (error) {
      failure = error.message;
    }
    switching = false;
    draw();
    if (failure) {
      setText(refusal, failure);
      refusal.hidden = false;
    }
    return !failure;
  }

  async function retry() {
    access.focus();
    await setAccess(false);
    if (!app.data.settings.phone_access) await setAccess(true);
  }

  const adding = () => {
    const { adding_until: until } = app.data.phones;
    return app.data.settings.phone_access && until !== null && until > Date.now() ? until : null;
  };

  function drawAdding() {
    clearTimeout(ticking);
    ticking = null;
    const until = adding();
    const wasOn = !cancel.hidden;
    const hadFocus = [add, cancel].includes(document.activeElement);
    add.disabled = Boolean(until);
    cancel.hidden = !until;
    if (hadFocus && wasOn !== Boolean(until)) (until ? cancel : add).focus();
    byId("phone-add-note").classList.toggle("away", Boolean(until));
    byId("phone-countdown").classList.toggle("away", !until);
    if (!until) return;
    const left = until - Date.now();
    setText(byId("phone-left"), timeLeft(left));
    if (!document.hidden && app.layout.isShown("settings")) ticking = setTimeout(drawAdding, left % 1000 || 1000);
  }

  async function press(button, command) {
    button.disabled = true;
    const done = await app.attempt(command);
    button.disabled = false;
    drawAdding();
    if (document.activeElement === document.body) (cancel.hidden ? add : cancel).focus();
    return done;
  }

  function deviceRow(device) {
    return el("li", {},
      icon("phone"),
      el("div", { class: "what" }, el("span", { class: "title" }), el("span", { class: "when" })),
      el("button", { type: "button", class: "outline", "aria-label": `Remove ${device.name}`, onclick: () => remove(device) }, "Remove"));
  }

  async function remove({ id, name }) {
    const sure = await app.ask(`Remove ${name}?`, "It can no longer control this PC. To use it again you would have to add and approve it again.", "Remove", true);
    if (sure && await app.attempt("phone_remove", { id })) app.announce(`${name} removed`);
  }

  function drawDevices() {
    const { devices } = app.data.phones;
    syncList(list, devices, (device) => device.id, deviceRow, (row, device) => {
      setText(row.querySelector(".title"), device.name);
      setText(row.querySelector(".when"), device.connected ? "Connected now" : device.last_seen === null ? "Not connected yet" : `Last seen ${lastSeen(device.last_seen)}`);
      row.classList.toggle("here", device.connected);
    });
    list.hidden = !devices.length;
    byId("phones-none").hidden = Boolean(devices.length);
    byId("phones-block").hidden = !devices.length && !app.data.settings.phone_access;
  }

  function drawPlace() {
    const { addresses, port, name, problem } = app.data.phones;
    const on = app.data.settings.phone_access;
    const trouble = on && !switching ? PROBLEMS[problem] : null;
    byId("phone-trouble").hidden = !trouble;
    setText(byId("phone-trouble-text"), trouble?.text ?? "");
    byId("phone-retry").hidden = !trouble?.retry;
    byId("phone-on").hidden = !on;
    byId("screen-view-row").hidden = !on;
    setText(byId("phone-pc"), name);
    byId("phone-manual").hidden = !addresses.length;
    byId("phone-address").replaceChildren(...addresses.map((address) => {
      const host = address.includes(":") && port !== USUAL_PORT ? `[${address}]` : address;
      return el("li", {}, port === USUAL_PORT ? host : `${host}:${port}`);
    }));
  }

  const pair = createPairing(app);

  function draw() {
    drawSwitch();
    drawPlace();
    drawAdding();
    drawDevices();
    pair.draw();
  }

  access.addEventListener("click", (event) => {
    if (switching) event.preventDefault();
  });
  access.addEventListener("change", () => setAccess(access.checked));
  byId("phone-retry").addEventListener("click", retry);
  add.addEventListener("click", async () => {
    if (await press(add, "phone_add")) app.announce("Waiting for a phone, for 5 minutes");
  });
  cancel.addEventListener("click", () => press(cancel, "phone_add_cancel"));
  document.addEventListener("visibilitychange", drawAdding);

  return { draw, shown: drawAdding };
}

function createPairing(app) {
  const dialog = byId("pair");
  const [yes, no] = [byId("pair-yes"), byId("pair-no")];
  const problem = byId("pair-problem");
  const keyOf = (request) => request && `${request.code} ${request.name}`;
  let shown = null;
  let answered = null;
  let settling = null;
  let answering = false;
  let joining = null;

  const stamps = () => app.data.phones.devices.map(({ id, added }) => `${id} ${added}`);

  function expect(name) {
    const known = new Set(stamps());
    const timer = setTimeout(() => {
      joining = null;
      app.notice("error", `${name} did not finish connecting. Try adding it again.`);
    }, TIME_TO_JOIN);
    joining = { name, known, timer };
  }

  function forget() {
    clearTimeout(joining?.timer);
    joining = null;
  }

  function welcome() {
    if (!joining || stamps().every((stamp) => joining.known.has(stamp))) return;
    app.notice("info", `${joining.name} can now control this PC. You can remove it in Settings.`);
    forget();
  }

  function finish() {
    clearTimeout(settling);
    shown = null;
    answering = false;
    if (dialog.open) dialog.close();
  }

  function draw() {
    welcome();
    const { request } = app.data.phones;
    const key = keyOf(request);
    if (key !== answered) answered = null;
    if (key === shown || (key && key === answered)) return;
    if (!key) {
      if (!answering) app.announce("The phone\u2019s request has ended");
      finish();
      return;
    }
    shown = key;
    answering = false;
    yes.disabled = true;
    clearTimeout(settling);
    settling = setTimeout(() => { yes.disabled = answering; }, SETTLE_BEFORE_ANSWER);
    no.disabled = false;
    problem.hidden = true;
    setText(byId("pair-name"), request.name);
    setText(byId("pair-code"), `${request.code.slice(0, 3)} ${request.code.slice(3)}`);
    setText(byId("pair-spoken"), [...request.code].join(" "));
    if (!dialog.open) dialog.showModal();
    byId("pair-title").focus();
  }

  async function answer(allow) {
    if (answering || !shown) return;
    const key = shown;
    const { name } = app.data.phones.request;
    answering = true;
    yes.disabled = true;
    no.disabled = true;
    problem.hidden = true;
    forget();
    if (allow) expect(name);
    try {
      await app.call("phone_answer", { yes: allow });
      if (shown === key) {
        answered = key;
        finish();
      }
      if (!allow) app.notice("info", `${name} was not allowed.`);
    } catch (error) {
      forget();
      if (shown !== key) return;
      answering = false;
      yes.disabled = false;
      no.disabled = false;
      setText(problem, error.message);
      problem.hidden = false;
      byId("pair-title").focus();
    }
  }

  yes.addEventListener("click", () => answer(true));
  no.addEventListener("click", () => answer(false));
  dialog.addEventListener("cancel", (event) => {
    event.preventDefault();
    answer(false);
  });
  dialog.addEventListener("close", () => {
    if (!shown) return;
    dialog.showModal();
    byId("pair-title").focus();
  });

  return { draw };
}
