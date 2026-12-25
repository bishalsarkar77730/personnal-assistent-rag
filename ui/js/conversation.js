import { byId, el, icon, setText } from "./dom.js";
import { clock, dayHeading, fileDate, sameDay, size } from "./format.js";
import { Prose } from "./markdown.js";

const KEEP = 200;
const NEAR_END = 48;
const TIME_GAP = 5 * 60 * 1000;

const SOURCES = {
  local: "From the model on this PC",
  cloud: "From Gemini",
  web: "From the web",
  device: "Done on this PC",
};

const EXAMPLES = [
  ["volume", "Volume 40 kar do", "Changes the PC’s volume"],
  ["find", "Resume wali PDF dhoondo", "Looks through your folders"],
  ["window", "Chrome kholo", "Opens any app you have installed"],
  ["camera", "Screenshot lo", "Saves a picture of the screen"],
  ["music", "कोई अच्छा गाना चला दो", "Plays music"],
  ["pointer", "Notepad mein doodh, ande aur bread ki list likho", "Opens Notepad and types it", "screen"],
];

const FILE_ICONS = {
  pdf: "text",
  document: "text",
  spreadsheet: "sheet",
  presentation: "slides",
  image: "image",
  video: "video",
  audio: "music",
  archive: "archive",
  code: "code",
  folder: "folder",
};

const GREETINGS = [[5, "Good night"], [12, "Good morning"], [17, "Good afternoon"], [21, "Good evening"], [24, "Good night"]];

export function createConversation(app) {
  const scroll = byId("scroll");
  const log = byId("log");
  const latest = byId("latest");
  const opening = byId("opening");
  const clear = byId("clear");
  const entries = new Map();
  const waiting = new Set();
  let frameRequested = false;
  let pinned = true;
  let ready = false;

  const atEnd = () => scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight < NEAR_END;

  function toEnd() {
    scroll.scrollTop = scroll.scrollHeight;
    pinned = true;
    latest.hidden = true;
  }

  function settle() {
    if (pinned) toEnd();
    else latest.hidden = atEnd();
  }

  function fileRow(file) {
    const reasonId = `cannot-open-${crypto.randomUUID()}`;
    const meta = [file.folder, fileDate(file.modified_ms), /^folder$/i.test(file.kind ?? "") ? null : size(file.size)].filter(Boolean).join(" · ");
    const act = (command, button) => async () => {
      button().disabled = true;
      try {
        await app.call(command, { path: file.path });
      } catch (error) {
        app.notice("error", error.message);
      }
      button().disabled = false;
    };
    const open = el("button", {
      type: "button",
      class: "outline",
      disabled: !file.can_open,
      "aria-label": `Open ${file.name}`,
      "aria-describedby": file.can_open ? null : reasonId,
      onclick: act("open_file", () => open),
    }, "Open");
    const reveal = el("button", {
      type: "button",
      class: "outline",
      "aria-label": `Show ${file.name} in its folder`,
      onclick: act("reveal_file", () => reveal),
    }, "Show in folder");
    return el("li", {},
      icon(FILE_ICONS[file.kind?.toLowerCase()] ?? "file"),
      el("div", {},
        el("p", { class: "file-name" }, file.name),
        el("p", { class: "file-meta", title: file.path }, meta),
        file.can_open ? null : el("p", { class: "file-meta", id: reasonId }, "Nova doesn’t open programs or scripts. Open it from its folder if you trust it."),
      ),
      el("div", { class: "actions" }, open, reveal),
    );
  }

  function draw(entry) {
    const { message } = entry;
    if (message.role === "user") {
      setText(entry.body, message.text);
      return;
    }
    entry.prose.render(message.text, message.streaming);
    const note = message.streaming ? null : SOURCES[message.source];
    entry.source.hidden = !note;
    setText(entry.source, note ?? "");
    entry.meta.hidden = !note && !entry.timed;
    const files = message.streaming ? [] : message.files ?? [];
    if (entry.files !== files.length) {
      entry.node.querySelector(".files")?.remove();
      if (files.length) entry.meta.before(el("ol", { class: "files", "aria-label": "Files found" }, ...files.map(fileRow)));
      entry.files = files.length;
    }
    entry.node.hidden = !message.text.trim() && !files.length;
  }

  function flush() {
    frameRequested = false;
    for (const id of waiting) {
      const entry = entries.get(id);
      if (entry) draw(entry);
    }
    waiting.clear();
    settle();
  }

  function schedule(id) {
    waiting.add(id);
    if (frameRequested) return;
    frameRequested = true;
    requestAnimationFrame(flush);
  }

  function lastMessage() {
    return [...entries.values()].at(-1)?.message ?? null;
  }

  function insert(message) {
    const previous = lastMessage();
    if (!previous || !sameDay(previous.at, message.at)) log.append(el("li", { class: "day" }, dayHeading(message.at)));
    const mine = message.role === "user";
    const timed = mine || !previous || message.at - previous.at > TIME_GAP;
    const body = el("div", { class: mine ? "said" : "prose" });
    const source = mine ? null : el("span", { class: "source", hidden: true });
    const meta = el("p", { class: "meta" }, source, timed ? el("time", { datetime: new Date(message.at).toISOString() }, clock(message.at)) : null);
    const node = el("li", { class: `message ${mine ? "user" : "assistant"}` },
      mine ? null : el("img", { class: "badge", src: "logo.svg", alt: "", width: 24, height: 24 }),
      el("span", { class: "unseen" }, mine ? "You: " : "Nova: "),
      body,
      meta,
    );
    const entry = { message: { ...message }, node, body, source, meta, timed, prose: mine ? null : new Prose(body), files: 0 };
    entries.set(message.id, entry);
    log.append(node);
    draw(entry);
    return entry;
  }

  function prune() {
    while (entries.size > KEEP) {
      const [id, entry] = entries.entries().next().value;
      entry.node.remove();
      entries.delete(id);
    }
    for (const heading of log.querySelectorAll(".day")) {
      if (!heading.nextElementSibling || heading.nextElementSibling.classList.contains("day")) heading.remove();
    }
  }

  function drawOpening() {
    const empty = ready && entries.size === 0;
    if (empty) opening.hidden = false;
    app.presence.draw();
    opening.hidden = !empty;
    clear.hidden = !ready || entries.size === 0;
    if (!empty) return;
    [...byId("examples").querySelectorAll(".effect")].forEach((node, index) => {
      const [, , effect, needs] = EXAMPLES[index];
      setText(node, screenBlocked(needs) ? "Needs Screen control, off in Settings" : effect);
    });
    const hour = new Date().getHours();
    setText(byId("greeting"), GREETINGS.find(([until]) => hour < until)[1]);
    byId("setup").hidden = app.data.has_key || app.data.settings.prefer_local;
  }

  const screenBlocked = (needs) => needs === "screen" && !app.data.settings.screen_control;

  byId("examples").append(...EXAMPLES.map(([shape, phrase, , needs]) =>
    el("li", {}, el("button", { type: "button", onclick: () => (screenBlocked(needs) ? app.openSettings("screen_control") : app.send(phrase)) },
      icon(shape),
      el("span", { class: "phrase" }, phrase),
      el("span", { class: "effect" }),
    ))));

  scroll.addEventListener("scroll", () => {
    pinned = atEnd();
    if (pinned) latest.hidden = true;
  }, { passive: true });
  byId("setup-key").addEventListener("click", () => app.openSettings("key"));
  latest.addEventListener("click", () => {
    toEnd();
    byId("entry").focus();
  });
  new ResizeObserver(() => pinned && toEnd()).observe(scroll);

  log.addEventListener("click", (event) => {
    const anchor = event.target.closest("a[data-external]");
    if (!anchor) return;
    event.preventDefault();
    app.openLink(anchor.href);
  });
  log.addEventListener("auxclick", (event) => {
    if (event.target.closest("a")) event.preventDefault();
  });
  log.addEventListener("dragstart", (event) => event.preventDefault());

  clear.addEventListener("click", async () => {
    const sure = await app.ask("Clear this conversation?", "Every message here is deleted from this PC. Your files and memories stay.", "Clear", true);
    if (sure) app.attempt("clear_chat");
  });

  return {
    load(messages) {
      ready = true;
      this.reset();
      for (const message of messages.slice(-KEEP)) insert(message);
      drawOpening();
      if (entries.size) toEnd();
      else pinned = false;
    },
    add(message) {
      const known = entries.get(message.id);
      if (known) {
        known.message = { ...message };
        schedule(message.id);
        return;
      }
      insert(message).node.classList.add("new");
      prune();
      drawOpening();
      if (message.role === "user") pinned = true;
      settle();
    },
    delta(id, text) {
      const entry = entries.get(id);
      if (!entry) return;
      entry.message.text += text;
      schedule(id);
    },
    restart(id) {
      const entry = entries.get(id);
      if (!entry) return;
      entry.message.text = "";
      entry.message.streaming = true;
      schedule(id);
    },
    done(message) {
      this.add({ ...message, streaming: false });
      if (message.role !== "assistant" || document.hidden) return;
      const files = message.files?.length ? ` ${message.files.length} files listed.` : "";
      app.announce(`${message.text}${files}`);
    },
    reset() {
      entries.clear();
      waiting.clear();
      log.replaceChildren();
      latest.hidden = true;
      pinned = false;
      drawOpening();
    },
    refresh: drawOpening,
    empty: () => entries.size === 0,
    following: () => pinned,
    streaming: () => Boolean(lastMessage()?.streaming),
    said: () => [...entries.values()].filter(({ message }) => message.role === "user").map(({ message }) => message.text),
  };
}
