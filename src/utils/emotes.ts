import React from "react";

const emoteCache = new Map<string, string>();
let fetchCompleted = false;
let fetchInFlight: Promise<void> | null = null;

const SAFE_EMOTE_ID_RE = /^[A-Za-z0-9_-]{1,64}$/;
const EMOTE_FETCH_TIMEOUT_MS = 8000;

async function fetchJsonWithTimeout(url: string): Promise<unknown> {
  const controller = new AbortController();
  const timer = globalThis.setTimeout(() => controller.abort(), EMOTE_FETCH_TIMEOUT_MS);
  try {
    const resp = await fetch(url, { signal: controller.signal });
    if (!resp.ok) {
      throw new Error(`HTTP ${resp.status}`);
    }
    return await resp.json();
  } finally {
    globalThis.clearTimeout(timer);
  }
}

export function preloadGlobalEmotes(): Promise<void> {
  if (fetchCompleted || typeof fetch === "undefined") {
    return Promise.resolve();
  }
  if (fetchInFlight) {
    return fetchInFlight;
  }

  fetchInFlight = Promise.allSettled([
    fetchJsonWithTimeout("https://7tv.io/v3/emote-sets/global").then((data) => {
      const emotes = (data as { emotes?: Array<{ name?: unknown; id?: unknown }> } | null)?.emotes;
      let added = 0;
      if (Array.isArray(emotes)) {
        for (const e of emotes) {
          if (
            typeof e?.name === "string" &&
            e.name.length > 0 &&
            typeof e?.id === "string" &&
            SAFE_EMOTE_ID_RE.test(e.id)
          ) {
            emoteCache.set(e.name, `https://cdn.7tv.app/emote/${e.id}/1x.webp`);
            added++;
          }
        }
      }
      return added;
    }),
    fetchJsonWithTimeout("https://api.betterttv.net/3/cached/emotes/global").then((list) => {
      let added = 0;
      if (Array.isArray(list)) {
        for (const e of list as Array<{ code?: unknown; id?: unknown }>) {
          if (
            typeof e?.code === "string" &&
            e.code.length > 0 &&
            typeof e?.id === "string" &&
            SAFE_EMOTE_ID_RE.test(e.id) &&
            !emoteCache.has(e.code)
          ) {
            emoteCache.set(e.code, `https://cdn.betterttv.net/emote/${e.id}/1x`);
            added++;
          }
        }
      }
      return added;
    }),
  ])
    .then((results) => {
      const anySucceeded = results.some((r) => r.status === "fulfilled");
      if (anySucceeded && emoteCache.size > 0) {
        fetchCompleted = true;
      }
    })
    .finally(() => {
      fetchInFlight = null;
    });

  return fetchInFlight;
}

export function renderTextWithEmotes(text: string): React.ReactNode {
  if (emoteCache.size === 0) return text;
  const parts = text.split(/(\s+)/);
  let hasAny = false;
  const nodes = parts.map((part, idx) => {
    const url = emoteCache.get(part);
    if (url) {
      hasAny = true;
      return React.createElement("img", {
        key: `${idx}-${part}`,
        src: url,
        alt: part,
        title: part,
        className: "inline-block h-[1.3em] w-auto align-middle mx-0.5",
        loading: "lazy",
      });
    }
    return part;
  });
  return hasAny ? nodes : text;
}
