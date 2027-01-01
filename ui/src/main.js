// Web UI for the rust-tmux desktop app. The Rust side owns windows, panes and
// PTYs; this file renders that state with xterm.js and forwards input.

import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { createKeymap, feedKey } from "./keymap.js";
import { addLink, loadLinks, removeLink, saveLinks } from "./links.js";
import "./style.css";

const keymap = createKeymap();
/** pane id -> { term, fit, host, rows, cols } */
const panes = new Map();
/** pane id -> output received before the pane was rendered */
const early = new Map();
let state = null;
let fitScheduled = false;

const layoutEl = document.getElementById("layout");
const tabsEl = document.getElementById("tabs");
const statusEl = document.getElementById("status");

const COMMANDS = {
  splitLeftRight: () => invoke("split", { axis: "leftRight" }),
  splitTopBottom: () => invoke("split", { axis: "topBottom" }),
  newWindow: () => invoke("new_window"),
  nextWindow: () => invoke("next_window"),
  prevWindow: () => invoke("prev_window"),
  selectWindow: (n) => invoke("select_window", { index: n }),
  focusNext: () => invoke("focus_next"),
  killPane: () => invoke("kill_active_pane"),
  quit: () => invoke("quit_app"),
};

function reportError(error) {
  console.error(error);
  statusEl.textContent = `error: ${error}`;
}

function bytesFromBase64(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function onKey(ev) {
  if (ev.type !== "keydown") return true;
  const result = feedKey(keymap, ev);
  if (result.action === "forward") return true;
  if (result.action === "command") {
    COMMANDS[result.command](result.arg)
      .then((next) => next && render(next))
      .catch(reportError);
  }
  renderStatus();
  return false;
}

function createPane(id) {
  const host = document.createElement("div");
  host.className = "pane";

  const term = new Terminal({
    cursorBlink: true,
    scrollback: 2000,
    fontFamily: 'Menlo, Consolas, "DejaVu Sans Mono", monospace',
    fontSize: 13,
    theme: { background: "#1b1d26", foreground: "#e6e6ea", cursor: "#4ade80" },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.open(host);
  term.attachCustomKeyEventHandler(onKey);
  term.onData((data) => {
    invoke("write_pane", { id, data }).catch(reportError);
  });
  host.addEventListener("mousedown", () => {
    invoke("focus_pane", { id }).then(render).catch(reportError);
  });

  const entry = { term, fit, host, rows: 0, cols: 0 };
  panes.set(id, entry);
  const queued = early.get(id);
  if (queued) {
    for (const bytes of queued) term.write(bytes);
    early.delete(id);
  }
  return entry;
}

function buildTree(node, activeId) {
  if (node.kind === "pane") {
    const entry = panes.get(node.id) ?? createPane(node.id);
    entry.host.classList.toggle("active", node.id === activeId);
    return entry.host;
  }
  const el = document.createElement("div");
  el.className = `split ${node.axis === "leftRight" ? "lr" : "tb"}`;
  el.append(buildTree(node.first, activeId), buildTree(node.second, activeId));
  return el;
}

function collectPaneIds(node, out) {
  if (node.kind === "pane") {
    out.add(node.id);
  } else {
    collectPaneIds(node.first, out);
    collectPaneIds(node.second, out);
  }
  return out;
}

function render(next) {
  state = next;
  const win = state.windows[state.current];

  // Keep terminals for every window alive, including hidden ones.
  const live = new Set();
  for (const w of state.windows) collectPaneIds(w.tree, live);
  for (const [id, entry] of panes) {
    if (!live.has(id)) {
      entry.term.dispose();
      panes.delete(id);
    }
  }

  layoutEl.replaceChildren(win ? buildTree(win.tree, win.active) : document.createElement("div"));
  renderTabs();
  renderStatus();
  if (win) {
    const active = panes.get(win.active);
    if (active) active.term.focus();
  }
  scheduleFit();
}

function renderTabs() {
  tabsEl.replaceChildren(
    ...state.windows.map((w, i) => {
      const button = document.createElement("button");
      button.className = i === state.current ? "tab current" : "tab";
      button.textContent = `${i}:${w.name}`;
      button.addEventListener("click", () => {
        invoke("select_window", { index: i }).then(render).catch(reportError);
      });
      return button;
    }),
  );
}

function renderStatus() {
  statusEl.textContent = keymap.pending
    ? "PREFIX  %: split  \": split below  o: next pane  x: kill  c: new window  n/p: switch  d: quit"
    : "Ctrl-b: prefix";
  document.body.classList.toggle("prefix", keymap.pending);
}

function scheduleFit() {
  if (fitScheduled) return;
  fitScheduled = true;
  requestAnimationFrame(() => {
    fitScheduled = false;
    fitAll();
  });
}

function fitAll() {
  for (const [id, entry] of panes) {
    if (!entry.host.isConnected) continue;
    entry.fit.fit();
    const { rows, cols } = entry.term;
    if (rows !== entry.rows || cols !== entry.cols) {
      entry.rows = rows;
      entry.cols = cols;
      invoke("resize_pane", { id, rows, cols }).catch(reportError);
    }
  }
}

// Link list panel: add and remove links, open them in the default browser.
const linksToggle = document.getElementById("links-toggle");
const linksEl = document.getElementById("links");
const linkForm = document.getElementById("link-form");
const linkInput = document.getElementById("link-input");
const linkError = document.getElementById("link-error");
const linkList = document.getElementById("link-list");

const LINK_ERRORS = {
  empty: "Enter a link.",
  scheme: "Only http and https links are allowed.",
  invalid: "That is not a valid link.",
  duplicate: "That link is already in the list.",
};

let links = loadLinks(localStorage);

function renderLinks() {
  linkList.replaceChildren(
    ...links.map((url, index) => {
      const li = document.createElement("li");

      const open = document.createElement("a");
      open.href = url;
      open.textContent = url;
      open.addEventListener("click", (ev) => {
        ev.preventDefault();
        openUrl(url).catch(reportError);
      });

      const remove = document.createElement("button");
      remove.type = "button";
      remove.textContent = "Remove";
      remove.setAttribute("aria-label", `Remove ${url}`);
      remove.addEventListener("click", () => {
        links = removeLink(links, index);
        saveLinks(localStorage, links);
        renderLinks();
      });

      li.append(open, remove);
      return li;
    }),
  );
}

function setupLinks() {
  renderLinks();

  linksToggle.addEventListener("click", () => {
    const show = linksEl.hidden;
    linksEl.hidden = !show;
    linksToggle.setAttribute("aria-expanded", String(show));
    if (show) linkInput.focus();
  });

  linkForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    const result = addLink(links, linkInput.value);
    linkError.textContent = result.error ? (LINK_ERRORS[result.error] ?? "Could not add that link.") : "";
    if (result.error) return;
    links = result.list;
    saveLinks(localStorage, links);
    linkInput.value = "";
    renderLinks();
  });
}

async function start() {
  window.addEventListener("resize", scheduleFit);
  new ResizeObserver(scheduleFit).observe(layoutEl);

  await listen("state", (event) => render(event.payload));
  await listen("pane-output", (event) => {
    const { id, data } = event.payload;
    const bytes = bytesFromBase64(data);
    const entry = panes.get(id);
    if (entry) {
      entry.term.write(bytes);
    } else {
      const queued = early.get(id) ?? [];
      queued.push(bytes);
      early.set(id, queued);
    }
  });

  setupLinks();
  render(await invoke("init"));
}

start().catch(reportError);
