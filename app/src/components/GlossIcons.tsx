// Destino Downloader — ícones coloridos com relevo (estilo Windows clássico + vidro), desenhados
// para o projeto. `<GlossDefs />` entra uma vez por janela (gradientes compartilhados) e
// `<GlossIcon name=… />` usa o símbolo. Tudo em SVG: nítido em 100 % a 200 % de escala.

import type { ReactElement } from "react";

const G = {
  blue: "url(#dd-g-blue)",
  green: "url(#dd-g-green)",
  emerald: "url(#dd-g-emerald)",
  red: "url(#dd-g-red)",
  amber: "url(#dd-g-amber)",
  silver: "url(#dd-g-silver)",
  gold: "url(#dd-g-gold)",
  purple: "url(#dd-g-purple)",
  folder: "url(#dd-g-folder)",
  gloss: "url(#dd-g-gloss)",
  dark: "url(#dd-g-dark)",
};

const gloss = (cx = 16, cy = 9, rx = 9.5, ry = 5.5) => <ellipse cx={cx} cy={cy} rx={rx} ry={ry} fill={G.gloss} />;
const ring = (fill: string, stroke: string) => <circle cx="16" cy="16" r="13" fill={fill} stroke={stroke} />;

/** Desenhos 32×32 de cada ícone. */
const ICONS: Record<string, ReactElement> = {
  "add-link": (
    <>
      <circle cx="15" cy="15" r="12" fill={G.emerald} stroke="#063d24" />
      <path d="M3.5 15h23M15 3.5c-6 7-6 16 0 23M15 3.5c6 7 6 16 0 23M5.5 9h19M5.5 21h19" stroke="#d9ffe9" strokeOpacity=".5" fill="none" />
      {gloss(15, 9, 9, 5)}
      <circle cx="24" cy="24" r="7" fill={G.green} stroke="#0e5a18" />
      <path d="M24 20v8M20 24h8" stroke="#fff" strokeWidth="2.4" strokeLinecap="round" />
    </>
  ),
  "add-torrent": (
    <>
      <path d="M6 5h7v11a3 3 0 0 0 6 0V5h7v11a10 10 0 0 1-20 0z" fill={G.red} stroke="#6e1408" />
      <rect x="6" y="5" width="7" height="5" fill={G.silver} stroke="#4d5763" />
      <rect x="19" y="5" width="7" height="5" fill={G.silver} stroke="#4d5763" />
      <path d="M8 14q0 9 8 10" stroke="#fff" strokeOpacity=".45" strokeWidth="1.6" fill="none" />
    </>
  ),
  capture: (
    <>
      <rect x="5" y="4" width="20" height="25" rx="2" fill={G.silver} stroke="#3f4954" />
      <rect x="10" y="2" width="10" height="5" rx="1.5" fill={G.gold} stroke="#6b5420" />
      <path d="M9 12h12M9 16h12M9 20h8" stroke="#00a86b" strokeWidth="1.8" />
      <circle cx="23" cy="23" r="6.5" fill={G.emerald} stroke="#063d24" />
      <path d="M20.2 23.3a2 2 0 0 1 0-2.8l1-1a2 2 0 0 1 2.8 2.8M25.8 22.7a2 2 0 0 1 0 2.8l-1 1a2 2 0 0 1-2.8-2.8" stroke="#fff" strokeWidth="1.5" fill="none" strokeLinecap="round" />
    </>
  ),
  video: (
    <>
      <rect x="3" y="7" width="26" height="19" rx="3" fill={G.purple} stroke="#3b0f73" />
      <path d="M13 11.5l8 5-8 5z" fill="#fff" />
      <path d="M3 11h26" stroke="#fff" strokeOpacity=".25" />
      <ellipse cx="16" cy="9" rx="12" ry="3.5" fill={G.gloss} opacity=".7" />
    </>
  ),
  resume: (
    <>
      {ring(G.green, "#145c12")}
      <path d="M13 9.5l9 6.5-9 6.5z" fill="#fff" />
      {gloss()}
    </>
  ),
  pause: (
    <>
      {ring(G.amber, "#7a4a04")}
      <rect x="11" y="9.5" width="3.6" height="13" rx="1" fill="#fff" />
      <rect x="17.4" y="9.5" width="3.6" height="13" rx="1" fill="#fff" />
      {gloss()}
    </>
  ),
  stop: (
    <>
      {ring(G.red, "#6e1408")}
      <rect x="10.5" y="10.5" width="11" height="11" rx="1.5" fill="#fff" />
      {gloss()}
    </>
  ),
  delete: (
    <>
      <path d="M8 10h16l-1.6 18H9.6z" fill={G.silver} stroke="#3f4954" />
      <rect x="6" y="6" width="20" height="4" rx="1.2" fill={G.silver} stroke="#3f4954" />
      <rect x="13" y="3.5" width="6" height="3" rx="1" fill="none" stroke="#3f4954" />
      <path d="M12.5 13v12M16 13v12M19.5 13v12" stroke="#59646f" />
    </>
  ),
  "open-folder": (
    <>
      <path d="M2.5 7.5h10l2.5 2.5h14.5v16h-27z" fill="#c99a1c" stroke="#7a5a0c" />
      <path d="M2.5 12.5h27v13.5h-27z" fill={G.folder} stroke="#a37a10" />
      <path d="M4 14h24" stroke="#fff" strokeOpacity=".55" />
    </>
  ),
  scheduler: (
    <>
      <circle cx="16" cy="17" r="12.5" fill={G.emerald} stroke="#063d24" />
      <circle cx="16" cy="17" r="9.5" fill="#f4faf6" stroke="#7fd6ad" />
      <path d="M16 11v6.5l4 2.5" stroke="#0b3b25" strokeWidth="2" strokeLinecap="round" fill="none" />
      <ellipse cx="16" cy="10" rx="8.5" ry="4.5" fill={G.gloss} opacity=".6" />
    </>
  ),
  options: (
    <>
      <circle cx="16" cy="16" r="10" fill="none" stroke={G.silver} strokeWidth="6" strokeDasharray="3.6 3.25" />
      <circle cx="16" cy="16" r="9" fill={G.silver} stroke="#3f4954" />
      <circle cx="16" cy="16" r="3.6" fill="#1b2420" stroke="#0b100e" />
      <circle cx="16" cy="16" r="1.6" fill="#00e676" />
    </>
  ),
  // ---- barra lateral (16 px) ----
  all: (
    <>
      <rect x="4" y="5" width="24" height="22" rx="3" fill={G.silver} stroke="#3f4954" />
      <path d="M8 11h16M8 16h16M8 21h11" stroke="#00a86b" strokeWidth="2.2" />
    </>
  ),
  downloading: (
    <>
      {ring(G.green, "#145c12")}
      <path d="M16 8v12M10.5 15l5.5 5.5 5.5-5.5" stroke="#fff" strokeWidth="3" fill="none" strokeLinecap="round" strokeLinejoin="round" />
    </>
  ),
  completed: (
    <>
      {ring(G.emerald, "#063d24")}
      <path d="M9.5 16.5l4.5 4.5 8.5-9" stroke="#fff" strokeWidth="3" fill="none" strokeLinecap="round" strokeLinejoin="round" />
    </>
  ),
  paused: (
    <>
      {ring(G.amber, "#7a4a04")}
      <rect x="11" y="9.5" width="3.8" height="13" rx="1" fill="#fff" />
      <rect x="17.2" y="9.5" width="3.8" height="13" rx="1" fill="#fff" />
    </>
  ),
  queued: (
    <>
      {ring(G.silver, "#3f4954")}
      <path d="M10 11h12M10 16h12M10 21h8" stroke="#0b3b25" strokeWidth="2.4" strokeLinecap="round" />
    </>
  ),
  scheduled: (
    <>
      {ring(G.blue, "#0b3d80")}
      <path d="M16 9v7.5l4.5 3" stroke="#fff" strokeWidth="2.6" fill="none" strokeLinecap="round" />
    </>
  ),
  failed: (
    <>
      {ring(G.red, "#6e1408")}
      <path d="M11 11l10 10M21 11l-10 10" stroke="#fff" strokeWidth="3" strokeLinecap="round" />
    </>
  ),
  folder: (
    <>
      <path d="M2.5 7.5h10l2.5 2.5h14.5v16h-27z" fill="#c99a1c" />
      <path d="M2.5 11.5h27v14.5h-27z" fill={G.folder} stroke="#a37a10" />
    </>
  ),
  "cat-video": (
    <>
      <rect x="3" y="7" width="26" height="19" rx="2.5" fill={G.purple} stroke="#3b0f73" />
      <path d="M13 11.5l8 5-8 5z" fill="#fff" />
    </>
  ),
  "cat-audio": (
    <>
      <path d="M12 23V8l14-3v15" fill="none" stroke="#c4a35a" strokeWidth="3" />
      <circle cx="9" cy="23" r="4.5" fill={G.gold} stroke="#6b5420" />
      <circle cx="23" cy="20" r="4.5" fill={G.gold} stroke="#6b5420" />
    </>
  ),
  "cat-image": (
    <>
      <rect x="3" y="5" width="26" height="22" rx="2.5" fill={G.blue} stroke="#0b3d80" />
      <path d="M5 24l7-8 5 5 4-4 6 7z" fill="#00e676" />
      <circle cx="22" cy="11" r="2.8" fill="#fff4b0" />
    </>
  ),
  "cat-archive": (
    <>
      <rect x="4" y="6" width="24" height="21" rx="2" fill={G.gold} stroke="#6b5420" />
      <path d="M4 12h24" stroke="#6b5420" />
      <rect x="13" y="6" width="6" height="12" fill={G.silver} stroke="#3f4954" />
      <rect x="14.5" y="14" width="3" height="5" rx="1" fill="#1b2420" />
    </>
  ),
  "cat-program": (
    <>
      <rect x="3" y="5" width="26" height="22" rx="2.5" fill={G.silver} stroke="#3f4954" />
      <rect x="3" y="5" width="26" height="5" rx="2.5" fill={G.emerald} />
      <path d="M9 15l4 3-4 3M15 22h7" stroke="#0b3b25" strokeWidth="2.2" fill="none" strokeLinecap="round" />
    </>
  ),
  "cat-document": (
    <>
      <path d="M7 3h13l6 6v20H7z" fill="#f4f6f5" stroke="#3f4954" />
      <path d="M20 3v6h6" fill="#cfd8d4" stroke="#3f4954" />
      <path d="M10.5 14h12M10.5 18h12M10.5 22h8" stroke="#5cb8f5" strokeWidth="1.8" />
    </>
  ),
  "cat-game": (
    <>
      <path d="M6 11h20a4 4 0 0 1 4 4v5a4 4 0 0 1-7 2.6l-2-2.6h-10l-2 2.6A4 4 0 0 1 2 20v-5a4 4 0 0 1 4-4z" fill={G.dark} stroke="#00a86b" />
      <path d="M9 14v6M6 17h6" stroke="#00e676" strokeWidth="2" strokeLinecap="round" />
      <circle cx="22" cy="15.5" r="1.6" fill="#ef5350" />
      <circle cx="25" cy="18.5" r="1.6" fill="#e9b949" />
    </>
  ),
  "cat-torrent": (
    <>
      <path d="M7 6h6v10a3 3 0 0 0 6 0V6h6v10a9 9 0 0 1-18 0z" fill={G.red} stroke="#6e1408" />
      <rect x="7" y="6" width="6" height="4.5" fill={G.silver} />
      <rect x="19" y="6" width="6" height="4.5" fill={G.silver} />
    </>
  ),
  "cat-other": (
    <>
      <rect x="4" y="4" width="10.5" height="10.5" rx="2" fill={G.emerald} />
      <rect x="17.5" y="4" width="10.5" height="10.5" rx="2" fill={G.silver} />
      <rect x="4" y="17.5" width="10.5" height="10.5" rx="2" fill={G.silver} />
      <rect x="17.5" y="17.5" width="10.5" height="10.5" rx="2" fill={G.gold} />
    </>
  ),
  queue: (
    <>
      {ring(G.green, "#145c12")}
      <path d="M13 10l8 6-8 6z" fill="#fff" />
    </>
  ),
  night: (
    <>
      <circle cx="16" cy="16" r="13" fill={G.dark} stroke="#00a86b" />
      <path d="M19 8.5a8 8 0 1 0 5 13.5A9 9 0 0 1 19 8.5z" fill="#e9eef0" />
    </>
  ),
  trash: (
    <>
      <path d="M8 10h16l-1.6 18H9.6z" fill={G.silver} stroke="#3f4954" />
      <rect x="6" y="6" width="20" height="4" rx="1.2" fill={G.silver} stroke="#3f4954" />
    </>
  ),
  tools: (
    <>
      <path d="M20 4a6 6 0 0 0-5.6 8.2L4.5 22.1a2.6 2.6 0 0 0 3.7 3.7l9.9-9.9A6 6 0 0 0 26 10.5l-3.6 3.6-3.4-.9-.9-3.4L21.7 6A6 6 0 0 0 20 4z" fill={G.silver} stroke="#3f4954" />
    </>
  ),
  grabber: (
    <>
      <circle cx="13" cy="13" r="8.5" fill={G.emerald} stroke="#063d24" />
      <path d="M19.5 19.5l7 7" stroke={G.silver} strokeWidth="4.5" strokeLinecap="round" />
      {gloss(13, 9, 6, 3.5)}
    </>
  ),
  limiter: (
    <>
      <path d="M4 22a12 12 0 1 1 24 0" fill={G.dark} stroke="#00a86b" strokeWidth="2" />
      <path d="M16 22l6-8" stroke="#00e676" strokeWidth="2.6" strokeLinecap="round" />
      <circle cx="16" cy="22" r="2.4" fill="#c4a35a" />
    </>
  ),
};

export type GlossName = keyof typeof ICONS;

/** Gradientes usados pelos ícones; uma vez por janela. */
export function GlossDefs() {
  const lin = (id: string, a: string, b: string, c: string) => (
    <linearGradient id={id} x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stopColor={a} />
      <stop offset=".5" stopColor={b} />
      <stop offset="1" stopColor={c} />
    </linearGradient>
  );
  return (
    <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden="true" focusable="false">
      <defs>
        {lin("dd-g-blue", "#bfe4ff", "#3a96ea", "#145ab5")}
        {lin("dd-g-green", "#c9f7a8", "#43d85b", "#1d7e1a")}
        {lin("dd-g-emerald", "#9ff5cf", "#00a86b", "#005c35")}
        {lin("dd-g-red", "#ffc0b0", "#ef5350", "#9b1c0c")}
        {lin("dd-g-amber", "#fff0b0", "#e9b949", "#a86b06")}
        {lin("dd-g-silver", "#ffffff", "#b8bfc5", "#6c7886")}
        {lin("dd-g-gold", "#f6e3a8", "#c4a35a", "#7c6024")}
        {lin("dd-g-purple", "#e6ccff", "#9a55e6", "#5a1fa6")}
        {lin("dd-g-folder", "#fff1b8", "#f1c94a", "#c99a1c")}
        {lin("dd-g-dark", "#2a3a33", "#151c19", "#0b100e")}
        <radialGradient id="dd-g-gloss" cx=".5" cy="0" r=".7">
          <stop offset="0" stopColor="#fff" stopOpacity=".85" />
          <stop offset="1" stopColor="#fff" stopOpacity="0" />
        </radialGradient>
      </defs>
    </svg>
  );
}

export function GlossIcon({ name, size = 32, className }: { name: GlossName | string; size?: number; className?: string }) {
  const art = ICONS[name] ?? ICONS["cat-other"];
  return (
    <svg className={`gicon${className ? ` ${className}` : ""}`} width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" focusable="false">
      {art}
    </svg>
  );
}

/** Ícone de categoria pelo id da categoria (vídeo, música…). */
export function categoryGloss(id: string): GlossName {
  const map: Record<string, GlossName> = {
    video: "cat-video",
    music: "cat-audio",
    audio: "cat-audio",
    images: "cat-image",
    image: "cat-image",
    compressed: "cat-archive",
    archives: "cat-archive",
    programs: "cat-program",
    documents: "cat-document",
    games: "cat-game",
    torrents: "cat-torrent",
    other: "cat-other",
  };
  return map[id] ?? "folder";
}
