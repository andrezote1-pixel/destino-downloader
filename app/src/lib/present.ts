// Pure presentation helpers: how an item's state, type and numbers are shown.

import type { IconName } from "../design/icons/names";
import { decimal, fileExtension, formatAgo, formatBytes, formatDuration, formatSpeed, hostOf, percent } from "./format";
import { t, tk } from "./i18n";
import type { Category, DownloadItem, PostAction, Progress, Queue, Status } from "./types";
import { formatRange, ltr } from "./videoPart";

export type Tone = "accent" | "success" | "warning" | "danger" | "info" | "neutral";
export type ProgressState = "active" | "paused" | "queued" | "completed" | "error";

export interface StatusView {
  label: string;
  /** Longer text for tooltips / the status column (error message, queue position…). */
  detail: string;
  tone: Tone;
  icon: IconName;
  bar: ProgressState;
}

const STATUS: Record<Status, Omit<StatusView, "detail">> = {
  idle: { label: tk("Stopped"), tone: "neutral", icon: "status-paused", bar: "queued" },
  queued: { label: tk("Queued"), tone: "neutral", icon: "status-queued", bar: "queued" },
  connecting: { label: tk("Connecting"), tone: "accent", icon: "status-waiting", bar: "active" },
  downloading: { label: tk("Downloading"), tone: "accent", icon: "status-downloading", bar: "active" },
  retrying: { label: tk("Retrying"), tone: "warning", icon: "status-waiting", bar: "paused" },
  paused: { label: tk("Paused"), tone: "warning", icon: "status-paused", bar: "paused" },
  processing: { label: tk("Processing"), tone: "info", icon: "status-merging", bar: "active" },
  completed: { label: tk("Completed"), tone: "success", icon: "status-completed", bar: "completed" },
  failed: { label: tk("Failed"), tone: "danger", icon: "status-error", bar: "error" },
};

export function statusView(item: DownloadItem, progress?: Progress | null): StatusView {
  const status = progress?.status ?? item.status;
  const base = STATUS[status] ?? STATUS.idle;
  const label = t(base.label);
  let detail = label;
  if (status === "failed" && item.error) detail = item.error;
  else if (status === "processing" && progress?.detail) detail = progress.detail;
  else if (status === "retrying" && progress?.detail) detail = progress.detail;
  else if (status === "connecting") detail = t("Connecting…");
  return { ...base, label, detail };
}

/** Title-row status filter, applied on top of the sidebar view. */
export function matchesFilter(status: Status, filter: "all" | "active" | "queued" | "completed" | "failed" | "missing"): boolean {
  switch (filter) {
    case "missing":
      // Finished downloads whose file is gone (#225): decided by the file check, see `listIds`.
      return false;
    case "all":
      return true;
    case "active":
      return ["connecting", "downloading", "retrying", "processing"].includes(status);
    case "queued":
      return status === "queued" || status === "idle" || status === "paused";
    case "completed":
      return status === "completed";
    case "failed":
      return status === "failed";
  }
}

export const isUnfinished = (s: Status) => s !== "completed";
export const canPause = (s: Status) => ["queued", "connecting", "downloading", "retrying", "processing"].includes(s);
export const canResume = (s: Status) => ["idle", "paused", "failed"].includes(s);

/** Done bytes, total and 0..1 fraction (null when the size is unknown). A part of a video being
 *  cut has no size until it's done; its share done comes with the progress instead. */
export function progressOf(item: DownloadItem, progress?: Progress | null) {
  const done = progress?.downloaded ?? item.downloaded;
  const share = item.status === "completed" ? null : progress?.fraction;
  const total = share != null ? null : (progress?.size ?? item.size ?? null);
  const pct = item.status === "completed" ? 100 : share != null ? Math.min(100, Math.max(0, share * 100)) : percent(done, total);
  return { done, total, fraction: pct == null ? null : pct / 100, pct };
}

export function formatPct(pct: number | null): string {
  if (pct == null) return "—";
  if (pct >= 100) return "100%";
  return `${decimal(pct.toFixed(1))}%`;
}

/** "3.64 GB / 5.83 GB", or just the total once complete. */
export function bytesLine(item: DownloadItem, progress?: Progress | null): string {
  const { done, total } = progressOf(item, progress);
  if (item.status === "completed") return formatBytes(total ?? done);
  if (!total) return done ? formatBytes(done) : "";
  return `${formatBytes(done)} / ${formatBytes(total)}`;
}

// ---- file types -------------------------------------------------------------------

const EXT: Record<string, { icon: IconName; tint: string }> = {};
const add = (exts: string, icon: IconName, tint: string) => exts.split(" ").forEach((e) => (EXT[e] = { icon, tint }));
add("mp4 mkv webm mov avi m4v flv wmv ts m3u8 mpd", "file-video", "--type-video");
add("mp3 m4a flac wav ogg opus aac wma", "file-audio", "--type-audio");
add("jpg jpeg png gif webp avif bmp svg tif tiff heic raw", "file-image", "--type-image");
add("zip rar 7z tar gz xz zst bz2 tgz cab", "file-archive", "--type-archive");
add("pdf", "file-pdf", "--type-document");
add("doc docx txt md rtf odt xls xlsx csv ppt pptx epub", "file-document", "--type-document");
add("exe msi msix appx dmg pkg deb rpm appimage apk", "file-exe", "--type-program");
add("iso img vhd vhdx", "disk-image", "--type-program");
add("ttf otf woff woff2", "file-font", "--type-other");
add("js ts py rs go c cpp java json xml html css sh", "file-code", "--type-other");
add("torrent", "torrent", "--type-other");

export function fileVisual(item: Pick<DownloadItem, "fileName" | "kind" | "category">): { icon: IconName; tint: string } {
  if (item.kind === "torrent") return { icon: "magnet", tint: "--type-archive" };
  const byExt = EXT[fileExtension(item.fileName)];
  if (byExt) return byExt;
  if (item.kind === "video" || item.kind === "hls" || item.kind === "dash" || item.category === "video")
    return { icon: "file-video", tint: "--type-video" };
  if (item.category === "music") return { icon: "file-audio", tint: "--type-audio" };
  return { icon: "file", tint: "--type-other" };
}

const CATEGORY_ICONS: Record<string, IconName> = {
  video: "video",
  music: "music",
  documents: "documents",
  programs: "programs",
  compressed: "compressed",
  images: "images",
  games: "puzzle",
  torrents: "torrent",
  other: "other",
};

// Built-in categories and queues come from the core with English names: show them translated
// while they keep that name (a renamed one shows as typed). Folders on disk keep the real name.
const BUILTIN_NAMES = new Set([
  tk("Video"),
  tk("Music"),
  tk("Documents"),
  tk("Programs"),
  tk("Compressed"),
  tk("Images"),
  tk("Games"),
  tk("Torrents"),
  tk("Other"),
  tk("Main queue"),
  tk("One at a time"),
]);

/** A category's or queue's name as shown in the UI. */
export const displayName = (name: string): string => (BUILTIN_NAMES.has(name) ? t(name) : name);

/** The category of a set of files (a torrent): the one its largest file belongs to, else "other". */
export function categoryForFiles(files: { path: string; size: number }[], categories: Pick<Category, "id" | "extensions">[]): string {
  const biggest = files.reduce<{ path: string; size: number } | null>((a, f) => (!a || f.size > a.size ? f : a), null);
  const ext = biggest ? fileExtension(biggest.path) : "";
  const match = ext ? categories.find((c) => c.extensions.some((e) => e.replace(/^\./, "").toLowerCase() === ext)) : undefined;
  return match?.id ?? "other";
}

/** Icons a category can be given in its dialog (#188), from Prism's own set. */
export const CATEGORY_ICON_CHOICES: IconName[] = [
  "custom-folder",
  "video",
  "music",
  "images",
  "documents",
  "file-pdf",
  "compressed",
  "programs",
  "file-exe",
  "disk-image",
  "file-code",
  "file-font",
  "torrent",
  "model",
  "subtitle",
  "hard-drive",
  "globe",
  "star",
  "tag",
  "other",
];

/** A category's icon: the one picked for it (#188), else its built-in one, else a folder. The
 *  core stores built-in categories' icons as "cat-…" names, which aren't picks. */
export function categoryIcon(c: Pick<Category, "id" | "builtin"> & { icon?: string }): IconName {
  if (c.icon && c.icon !== "custom-folder" && (CATEGORY_ICON_CHOICES as string[]).includes(c.icon)) return c.icon as IconName;
  return CATEGORY_ICONS[c.id] ?? "custom-folder";
}

/** "host · category" meta line under a file name. */
export function metaLine(item: DownloadItem, categories: Category[]): string {
  const host = item.media?.site || hostOf(item.finalUrl || item.url) || (item.url.startsWith("magnet:") ? "BitTorrent" : "");
  const quality = item.media?.quality;
  const cat = displayName(categories.find((c) => c.id === item.category)?.name ?? "");
  const part = item.media?.section ? t("Part {range}", { range: ltr(formatRange(item.media.section)) }) : null;
  return [host, quality || cat, part].filter(Boolean).join(" · ");
}

// ---- input helpers ------------------------------------------------------------------

const URL_RE = /^(https?|ftps?):\/\/[^\s]+$/i;

export function looksLikeUrl(text: string): boolean {
  const s = text.trim();
  return URL_RE.test(s) || isTorrentLink(s);
}

export function isTorrentLink(url: string): boolean {
  const u = url.trim().toLowerCase();
  return u.startsWith("magnet:?") || /\.torrent(?:[?#].*)?$/.test(u);
}

/** Extract URLs from dropped/pasted text (uri-list or plain text). */
export function extractUrls(text: string): string[] {
  const out: string[] = [];
  for (const raw of text.split(/[\s\r\n]+/)) {
    const s = raw.trim();
    if (!s || s.startsWith("#")) continue;
    if (looksLikeUrl(s) && !out.includes(s)) out.push(s);
  }
  return out;
}

export function bytesToBase64(bytes: Uint8Array): string {
  let bin = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  return btoa(bin);
}

/** Middle-truncate a file name keeping its extension. */
export function middleTruncate(name: string, max = 48): string {
  if (name.length <= max) return name;
  const ext = fileExtension(name);
  const tail = ext ? ext.length + 6 : 8;
  return `${name.slice(0, max - tail - 1)}…${name.slice(name.length - tail)}`;
}

// ---- Destino 1.1: frase de cada linha da lista ------------------------------------------

const lowerFirst = (text: string) => text.charAt(0).toLocaleLowerCase() + text.slice(1);

export type Health = { tone: "success" | "warning" | "danger"; text: string };

/** Torrent: quantas pessoas estão enviando, numa frase que se explica sozinha. */
export function torrentHealth(peers: number): Health {
  if (peers >= 5) return { tone: "success", text: t("Good: {count} people sending", { count: peers }) };
  if (peers >= 1) return { tone: "warning", text: peers === 1 ? t("Weak: 1 person sending") : t("Weak: {count} people sending", { count: peers }) };
  return { tone: "danger", text: t("Stalled: nobody sending right now") };
}

/** O link parou de valer (HTTP 403/410 ou "expired"): a linha oferece "Renovar link". */
export function isExpired(item: Pick<DownloadItem, "error" | "kind" | "status">): boolean {
  return item.status === "failed" && item.kind !== "torrent" && /\b(403|410)\b|expired|expirou/i.test(item.error ?? "");
}

/** Uma frase curta sob o nome: "620 MB de 1,0 GB · faltam 2 min", "Pausado em 37% · …". */
export function phraseOf(item: DownloadItem, progress: Progress | null | undefined, queues: Pick<Queue, "id" | "name" | "schedule" | "running">[] = []): string {
  const status = progress?.status ?? item.status;
  const p = progressOf(item, progress);
  const of = p.total ? t("{done} of {total}", { done: formatBytes(p.done), total: formatBytes(p.total) }) : p.done ? formatBytes(p.done) : "";
  const parts: string[] = [];
  switch (status) {
    case "downloading": {
      if (of) parts.push(of);
      if (progress?.etaSecs != null) parts.push(t("{time} left", { time: formatDuration(progress.etaSecs) }));
      break;
    }
    case "connecting":
      parts.push(t("Connecting…"));
      break;
    case "retrying":
    case "processing":
      parts.push(progress?.detail || statusView(item, progress).label);
      break;
    case "queued":
    case "idle": {
      const q = queues.find((x) => x.id === item.queueId);
      if (q && q.schedule.enabled && q.schedule.startTime && !q.running)
        parts.push(t("In the queue · starts at {time} ({queue})", { time: q.schedule.startTime, queue: displayName(q.name) }));
      else parts.push(status === "idle" ? t("Stopped") : t("In the queue"));
      if (of && p.done) parts.push(of);
      break;
    }
    case "paused":
      parts.push(p.pct != null ? t("Paused at {percent}", { percent: formatPct(p.pct) }) : t("Paused"));
      if (of) parts.push(of);
      break;
    case "failed":
      if (isExpired(item)) parts.push(p.pct != null && p.pct > 0 ? t("The link expired at {percent}", { percent: formatPct(p.pct) }) : t("The link expired"));
      else parts.push(item.error || t("Failed"));
      if (of && p.done) parts.push(of);
      break;
    case "completed": {
      parts.push(formatBytes(p.total ?? p.done));
      const after = afterPhrase(item);
      if (after) parts.push(after);
      else parts.push(item.finishedAt ? t("finished {when}", { when: lowerFirst(formatAgo(item.finishedAt)) }) : t("finished"));
      break;
    }
  }
  if (status !== "completed" && item.extra?.onComplete && item.extra.onComplete.type !== "none")
    parts.push(finishActionLabel(item.extra.onComplete));
  return parts.filter(Boolean).join(" · ");
}

/** Destino: what happens to a finished download now (unpacking, sharing), if anything. */
export function afterPhrase(item: DownloadItem): string | null {
  const cv = item.extra?.convert;
  if (cv?.state === "waiting" && item.status === "completed") return t("waiting to convert");
  if (cv?.state === "running") return t("converting to {format}", { format: shortFormat(cv.to) });
  if (cv?.state === "failed") return t("could not convert: {error}", { error: cv.error ?? "" });
  if (item.extra?.merge === "running") return t("joining the sound");
  if (item.extra?.merge === "failed") return t("no sound: could not join the audio");
  const x = item.extra?.extract;
  if (x) {
    switch (x.state) {
      case "waiting":
        return t("unpacks when the other parts finish");
      case "running":
        return t("unpacking {percent}", { percent: formatPct(x.progress * 100) });
      case "done":
        return x.files ? t("unpacked · {count} files", { count: x.files }) : t("unpacked");
      case "password":
        return t("needs a password to unpack");
      case "failed":
        return t("could not unpack");
    }
  }
  const sub = item.extra?.subtitle;
  if (sub?.kind === "ai") {
    switch (sub.state) {
      case "waiting":
        return t("waiting to make the subtitle with AI");
      case "model":
        return t("downloading the AI voice model (first time) · {pct}%", { pct: sub.progress ?? 0 });
      case "transcribing":
        return t("making the subtitle with AI · {pct}%", { pct: sub.progress ?? 0 });
      case "done":
        return /\.txt$/i.test(sub.files[0] ?? "") ? t("transcript made by AI") : t("subtitle made by AI");
      case "failed":
        return t("the AI could not make the subtitle: {error}", { error: sub.error ?? "" });
    }
  }
  if (sub) {
    const lyrics = sub.kind === "lyrics";
    switch (sub.state) {
      case "searching":
        return lyrics ? t("looking for the lyrics") : t("looking for a Portuguese subtitle");
      case "done":
        if (lyrics && item.extra?.tags?.state === "done") return t("cover, details and lyrics");
        return lyrics ? t("with lyrics") : t("Portuguese subtitle downloaded");
      case "none":
        return lyrics ? t("lyrics not found") : t("no Portuguese subtitle found");
      case "nokey":
        return t("no subtitle found (add the OpenSubtitles key)");
      case "failed":
        return lyrics ? t("could not get the lyrics") : t("could not get the subtitle");
    }
  }
  const tags = item.extra?.tags;
  if (tags?.state === "searching") return t("looking for the cover and details");
  if (tags?.state === "done") return tags.album ? t("cover and details · {album}", { album: [tags.album, tags.year].filter(Boolean).join(", ") }) : t("cover and details");
  const s = item.extra?.seeding;
  if (s?.active) return t("sharing · ↑ {speed} · ratio {ratio}", { speed: formatSpeed(s.uploadSpeed), ratio: decimal(s.ratio.toFixed(2)) });
  return convertedPhrase(item);
}

/** Destino: the label of a finish action ("then shuts down"). */
export function finishActionLabel(a: PostAction): string {
  switch (a.type) {
    case "shutdown":
      return t("then shuts down");
    case "sleep":
      return t("then sleeps");
    case "hibernate":
      return t("then hibernates");
    case "lock":
      return t("then locks");
    case "exit":
      return t("then closes Destino");
    case "sound":
      return t("then plays a sound");
    default:
      return "";
  }
}

/** Destino: a finished download a subtitle (or lyrics) can be looked for. */
export function canFindSubtitle(item: DownloadItem): boolean {
  if (item.status !== "completed") return false;
  if (item.extra?.music) return true;
  return item.kind === "torrent" || /\.(mkv|mp4|avi|m4v|mov|wmv|ts|m2ts|mpg|mpeg|webm)$/i.test(item.fileName);
}

/** Destino: a finished video or audio the built-in AI can make a subtitle or transcript of. */
export function canUseAi(item: DownloadItem): boolean {
  return item.status === "completed" && item.kind !== "torrent" && /\.(mp4|m4v|mkv|webm|avi|mov|wmv|flv|ts|mpg|mpeg|3gp|mp3|m4a|aac|ogg|opus|wav|flac|wma)$/i.test(item.fileName);
}

/** Destino: whether a file can be watched in a player (video or audio). */
export function isPlayable(fileName: string): boolean {
  return /\.(mp4|m4v|mkv|webm|avi|mov|ts|mpg|mpeg|wmv|flv|mp3|m4a|flac|ogg|opus|wav)$/i.test(fileName);
}

/** Destino: "Watch now" fits this item (a video/audio file or a torrent, running or done). */
export function canWatch(item: DownloadItem): boolean {
  if (item.kind === "video" || item.kind === "hls" || item.kind === "dash") return item.status === "completed";
  if (item.kind === "torrent") return item.status !== "failed";
  return isPlayable(item.fileName) && item.status !== "failed";
}

/** "Word", "PDF", "EPUB"… for the list's short phrases. */
function shortFormat(to: string): string {
  return ({ docx: "Word", pdf: "PDF", epub: "EPUB", txt: "TXT", odt: "ODT", xlsx: "Excel", xls: "Excel", csv: "CSV", ods: "ODS", pptx: "PowerPoint" } as Record<string, string>)[to] ?? to.toUpperCase();
}

/** A converted download: "converted from PDF". */
export function convertedPhrase(item: DownloadItem): string | null {
  const cv = item.extra?.convert;
  if (cv?.state !== "done" || !cv.original) return null;
  const from = /\.([^.]+)$/.exec(cv.original)?.[1]?.toUpperCase() ?? "";
  return from ? t("converted from {format}", { format: from }) : null;
}
