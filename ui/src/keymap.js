// Prefix-key state machine (Ctrl-b, like tmux). Pure: no DOM and no Tauri calls,
// so it can be unit-tested with `node --test`.

const PREFIX = "b";

const COMMANDS = {
  "%": "splitLeftRight",
  '"': "splitTopBottom",
  c: "newWindow",
  n: "nextWindow",
  p: "prevWindow",
  o: "focusNext",
  x: "killPane",
  d: "quit",
};

export function createKeymap() {
  return { pending: false };
}

function isPrefix(ev) {
  return ev.ctrlKey && !ev.altKey && !ev.metaKey && ev.key.toLowerCase() === PREFIX;
}

/// Decide what a keydown means.
/// - { action: "forward" }  send the key to the focused terminal
/// - { action: "swallow" }  consume the key, nothing to do
/// - { action: "command", command, arg? }  run an application command
export function feedKey(keymap, ev) {
  if (!keymap.pending) {
    if (isPrefix(ev)) {
      keymap.pending = true;
      return { action: "swallow" };
    }
    return { action: "forward" };
  }

  keymap.pending = false;
  if (isPrefix(ev)) {
    // Prefix pressed twice: send a literal Ctrl-b to the terminal.
    return { action: "forward" };
  }
  if (/^[0-9]$/.test(ev.key)) {
    return { action: "command", command: "selectWindow", arg: Number(ev.key) };
  }
  const command = COMMANDS[ev.key];
  if (command) {
    return { action: "command", command };
  }
  return { action: "swallow" };
}
