// Link list model for the rust-tmux panel. Pure functions: no DOM, no Tauri.
// Only http and https links are accepted, so a stored or typed value can never
// become a javascript: or file: target.

export const STORAGE_KEY = "rust-tmux.links";

const SCHEME = /^[a-z][a-z0-9+.-]*:/i;

/**
 * Turn user input into an absolute http(s) URL.
 * Returns { ok: true, url } or { ok: false, reason }.
 */
export function normalizeUrl(input) {
  const text = String(input ?? "").trim();
  if (!text) return { ok: false, reason: "empty" };

  let candidate = text;
  if (!text.includes("://")) {
    // "javascript:..." or "mailto:..." carry a scheme without "//": refuse them.
    if (SCHEME.test(text)) return { ok: false, reason: "scheme" };
    candidate = `https://${text}`;
  }

  let url;
  try {
    url = new URL(candidate);
  } catch {
    return { ok: false, reason: "invalid" };
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    return { ok: false, reason: "scheme" };
  }
  if (!url.hostname) return { ok: false, reason: "invalid" };
  return { ok: true, url: url.href };
}

/** Add a link to the list. Returns { list, error } and never mutates the input. */
export function addLink(list, input) {
  const result = normalizeUrl(input);
  if (!result.ok) return { list, error: result.reason };
  if (list.includes(result.url)) return { list, error: "duplicate" };
  return { list: [...list, result.url], error: null };
}

/** Remove the link at `index`. Out-of-range indexes leave the list unchanged. */
export function removeLink(list, index) {
  if (!Number.isInteger(index) || index < 0 || index >= list.length) return list;
  return list.filter((_, i) => i !== index);
}

/** Read the saved list. Anything malformed or unsafe is dropped. */
export function loadLinks(storage) {
  let raw;
  try {
    raw = JSON.parse(storage.getItem(STORAGE_KEY) ?? "[]");
  } catch {
    return [];
  }
  if (!Array.isArray(raw)) return [];
  const out = [];
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const result = normalizeUrl(item);
    if (result.ok && !out.includes(result.url)) out.push(result.url);
  }
  return out;
}

export function saveLinks(storage, list) {
  storage.setItem(STORAGE_KEY, JSON.stringify(list));
}
