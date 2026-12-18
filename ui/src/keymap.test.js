import { test } from "node:test";
import assert from "node:assert/strict";
import { createKeymap, feedKey } from "./keymap.js";

const ctrlB = { key: "b", ctrlKey: true, altKey: false, metaKey: false };
const key = (k) => ({ key: k, ctrlKey: false, altKey: false, metaKey: false });

test("plain keys are forwarded to the terminal", () => {
  const km = createKeymap();
  assert.deepEqual(feedKey(km, key("a")), { action: "forward" });
});

test("Ctrl-b arms the prefix and is swallowed", () => {
  const km = createKeymap();
  assert.deepEqual(feedKey(km, ctrlB), { action: "swallow" });
  assert.equal(km.pending, true);
});

test("prefix followed by a binding runs the command and disarms", () => {
  const km = createKeymap();
  feedKey(km, ctrlB);
  assert.deepEqual(feedKey(km, key("%")), { action: "command", command: "splitLeftRight" });
  assert.equal(km.pending, false);
});

test("every default binding maps to its command", () => {
  const cases = {
    '"': "splitTopBottom",
    c: "newWindow",
    n: "nextWindow",
    p: "prevWindow",
    o: "focusNext",
    x: "killPane",
    d: "quit",
  };
  for (const [k, command] of Object.entries(cases)) {
    const km = createKeymap();
    feedKey(km, ctrlB);
    assert.deepEqual(feedKey(km, key(k)), { action: "command", command }, `key ${k}`);
  }
});

test("digits select windows by number", () => {
  const km = createKeymap();
  feedKey(km, ctrlB);
  assert.deepEqual(feedKey(km, key("4")), {
    action: "command",
    command: "selectWindow",
    arg: 4,
  });
});

test("prefix pressed twice forwards a literal Ctrl-b", () => {
  const km = createKeymap();
  feedKey(km, ctrlB);
  assert.deepEqual(feedKey(km, ctrlB), { action: "forward" });
  assert.equal(km.pending, false);
});

test("unknown key after the prefix is swallowed and disarms", () => {
  const km = createKeymap();
  feedKey(km, ctrlB);
  assert.deepEqual(feedKey(km, key("z")), { action: "swallow" });
  assert.equal(km.pending, false);
});

test("Alt or Meta with b does not arm the prefix", () => {
  const km = createKeymap();
  assert.deepEqual(feedKey(km, { ...ctrlB, altKey: true }), { action: "forward" });
  assert.deepEqual(feedKey(km, { ...ctrlB, metaKey: true }), { action: "forward" });
  assert.equal(km.pending, false);
});
