import { test } from "node:test";
import assert from "node:assert/strict";
import { STORAGE_KEY, addLink, loadLinks, normalizeUrl, removeLink, saveLinks } from "./links.js";

function fakeStorage(initial) {
  const data = new Map(initial === undefined ? [] : [[STORAGE_KEY, initial]]);
  return {
    getItem: (key) => (data.has(key) ? data.get(key) : null),
    setItem: (key, value) => data.set(key, String(value)),
  };
}

test("normalizeUrl accepts http and https and adds https when no scheme is given", () => {
  assert.deepEqual(normalizeUrl("https://example.com/a"), { ok: true, url: "https://example.com/a" });
  assert.deepEqual(normalizeUrl("http://localhost:3000"), { ok: true, url: "http://localhost:3000/" });
  assert.deepEqual(normalizeUrl("example.com"), { ok: true, url: "https://example.com/" });
  assert.deepEqual(normalizeUrl("  example.com  "), { ok: true, url: "https://example.com/" });
});

test("normalizeUrl refuses empty, unsafe-scheme and malformed input", () => {
  assert.deepEqual(normalizeUrl(""), { ok: false, reason: "empty" });
  assert.deepEqual(normalizeUrl("   "), { ok: false, reason: "empty" });
  assert.deepEqual(normalizeUrl("javascript:alert(1)"), { ok: false, reason: "scheme" });
  assert.deepEqual(normalizeUrl("file:///etc/passwd"), { ok: false, reason: "scheme" });
  assert.deepEqual(normalizeUrl("mailto:a@b.c"), { ok: false, reason: "scheme" });
  assert.deepEqual(normalizeUrl("https://"), { ok: false, reason: "invalid" });
});

test("addLink appends a valid link and reports duplicates without changing the list", () => {
  const first = addLink([], "example.com");
  assert.deepEqual(first, { list: ["https://example.com/"], error: null });

  const dup = addLink(first.list, "https://example.com");
  assert.equal(dup.error, "duplicate");
  assert.deepEqual(dup.list, first.list);
});

test("addLink rejects bad input and leaves the list untouched", () => {
  const list = ["https://a.test/"];
  const result = addLink(list, "javascript:alert(1)");
  assert.equal(result.error, "scheme");
  assert.equal(result.list, list);
});

test("removeLink drops the item at the index and ignores out-of-range indexes", () => {
  const list = ["https://a.test/", "https://b.test/", "https://c.test/"];
  assert.deepEqual(removeLink(list, 1), ["https://a.test/", "https://c.test/"]);
  assert.equal(removeLink(list, 5), list);
  assert.equal(removeLink(list, -1), list);
  assert.equal(removeLink(list, 1.5), list);
  assert.equal(list.length, 3, "input list is not mutated");
});

test("saveLinks then loadLinks round-trips the list", () => {
  const storage = fakeStorage();
  saveLinks(storage, ["https://a.test/", "https://b.test/"]);
  assert.deepEqual(loadLinks(storage), ["https://a.test/", "https://b.test/"]);
});

test("loadLinks returns an empty list when nothing is stored", () => {
  assert.deepEqual(loadLinks(fakeStorage()), []);
});

test("loadLinks drops malformed JSON, non-array values and unsafe entries", () => {
  assert.deepEqual(loadLinks(fakeStorage("{not json")), []);
  assert.deepEqual(loadLinks(fakeStorage('{"a":1}')), []);
  const mixed = JSON.stringify(["https://ok.test/", "javascript:alert(1)", 42, "https://ok.test/", null]);
  assert.deepEqual(loadLinks(fakeStorage(mixed)), ["https://ok.test/"]);
});
