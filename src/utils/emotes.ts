import React from "react";

const emoteCache = new Map<string, string>();
let fetchCompleted = false;
let fetchInFlight: Promise<void> | null = null;

export function preloadGlobalEmotes(): Promise<void> {
  if (fetchCompleted || typeof fetch === "undefined") {
    return Promise.resolve();
  }
  if (fetchInFlight) {
    return fetchInFlight;
  }

  fetchInFlight = Promise.allSettled([
    fetch("https://7tv.io/v3/emote-sets/global")
      .then((r) => {
        if (!r.ok) throw new Error(`7TV HTTP ${r.status}`);
        return r.json();
      })
      .then((d) => {
        let added = 0;
        for (const e of d?.emotes ?? []) {
          if (e?.name && e?.id) {
            emoteCache.set(e.name, `https://cdn.7tv.app/emote/${e.id}/1x.webp`);
            added++;
          }
        }
        return added;
      }),
    fetch("https://api.betterttv.net/3/cached/emotes/global")
      .then((r) => {
        if (!r.ok) throw new Error(`BTTV HTTP ${r.status}`);
        return r.json();
      })
      .then((list) => {
        let added = 0;
        for (const e of list ?? []) {
          if (e?.code && e?.id && !emoteCache.has(e.code)) {
            emoteCache.set(e.code, `https://cdn.betterttv.net/emote/${e.id}/1x`);
            added++;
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
