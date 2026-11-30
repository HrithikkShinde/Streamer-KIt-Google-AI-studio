import React from "react";

const emoteCache = new Map<string, string>();
let fetchStarted = false;

export function preloadGlobalEmotes() {
  if (fetchStarted || typeof fetch === "undefined") return;
  fetchStarted = true;

  Promise.allSettled([
    fetch("https://7tv.io/v3/emote-sets/global")
      .then((r) => r.json())
      .then((d) => {
        for (const e of d?.emotes ?? []) {
          if (e?.name && e?.id) {
            emoteCache.set(e.name, `https://cdn.7tv.app/emote/${e.id}/1x.webp`);
          }
        }
      }),
    fetch("https://api.betterttv.net/3/cached/emotes/global")
      .then((r) => r.json())
      .then((list) => {
        for (const e of list ?? []) {
          if (e?.code && e?.id && !emoteCache.has(e.code)) {
            emoteCache.set(e.code, `https://cdn.betterttv.net/emote/${e.id}/1x`);
          }
        }
      }),
  ]).catch(() => {});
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
