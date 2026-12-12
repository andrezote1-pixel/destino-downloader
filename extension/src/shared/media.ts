import { t } from './i18n';
import type { StreamKind } from './protocol';
import { fileExtension, filenameFromUrl } from './rules';

export type MediaKind = 'hls' | 'dash' | 'video' | 'audio' | 'segment';

export interface MediaClassification {
  kind: MediaKind;
  streamKind: StreamKind;
}

const HLS_MIMES = ['application/vnd.apple.mpegurl', 'application/x-mpegurl', 'audio/mpegurl', 'audio/x-mpegurl'];
const DASH_MIMES = ['application/dash+xml'];
const SEGMENT_MIMES = ['video/mp2t', 'video/iso.segment', 'audio/iso.segment'];
const GENERIC_MIMES = ['', 'application/octet-stream', 'binary/octet-stream', 'text/plain', 'application/binary', 'application/x-www-form-urlencoded'];

const VIDEO_EXTS = ['MP4', 'M4V', 'WEBM', 'MKV', 'MOV', 'FLV', 'AVI', 'OGV', '3GP', 'WMV'];
const AUDIO_EXTS = ['MP3', 'M4A', 'AAC', 'OGG', 'OGA', 'OPUS', 'FLAC', 'WAV', 'WMA'];
const SEGMENT_EXTS = ['TS', 'M4S', 'M4F', 'CMFV', 'CMFA'];

/** Media we don't list because the page is resolved by the app instead (YouTube's chunked streams). */
export function isIgnoredMediaUrl(url: string): boolean {
  try {
    const u = new URL(url);
    return u.hostname.endsWith('googlevideo.com') || u.protocol === 'blob:' || u.protocol === 'data:';
  } catch {
    return true;
  }
}

/** Classifies a response as media (or not) from its URL, Content-Type and resource type. */
export function classifyMedia(input: { url: string; contentType?: string; resourceType?: string }): MediaClassification | null {
  const mime = (input.contentType ?? '').split(';')[0]!.trim().toLowerCase();
  const ext = fileExtension(input.url);
  if (HLS_MIMES.includes(mime) || (ext === 'M3U8' && (GENERIC_MIMES.includes(mime) || mime.includes('mpegurl')))) {
    return { kind: 'hls', streamKind: 'hls' };
  }
  if (DASH_MIMES.includes(mime) || (ext === 'MPD' && (GENERIC_MIMES.includes(mime) || mime.endsWith('xml')))) {
    return { kind: 'dash', streamKind: 'dash' };
  }
  if (SEGMENT_MIMES.includes(mime) || SEGMENT_EXTS.includes(ext)) {
    if (mime.startsWith('text/html') || mime.startsWith('image/')) return null;
    return { kind: 'segment', streamKind: 'direct' };
  }
  if (mime.startsWith('video/')) return { kind: 'video', streamKind: 'direct' };
  if (mime.startsWith('audio/')) return { kind: 'audio', streamKind: 'direct' };
  if (GENERIC_MIMES.includes(mime) || (input.resourceType === 'media' && !mime.startsWith('text/'))) {
    if (VIDEO_EXTS.includes(ext)) return { kind: 'video', streamKind: 'direct' };
    if (AUDIO_EXTS.includes(ext)) return { kind: 'audio', streamKind: 'direct' };
  }
  return null;
}

/** Identity of a media resource: URL without fragment and byte-range style query params. */
export function mediaKey(url: string): string {
  try {
    const u = new URL(url);
    u.hash = '';
    for (const p of ['range', 'bytes', 'rn', 'rbuf', 'bytestart', 'byteend', '_']) u.searchParams.delete(p);
    return u.toString();
  } catch {
    return url;
  }
}

/** Total resource size from a response: Content-Range total for 206, else Content-Length. */
export function totalSize(status: number, contentLength?: string, contentRange?: string): number | undefined {
  if (status === 206 && contentRange) {
    const m = /\/(\d+)\s*$/.exec(contentRange);
    if (m) return Number(m[1]);
  }
  if (contentLength && /^\d+$/.test(contentLength.trim())) {
    const n = Number(contentLength);
    return n > 0 ? n : undefined;
  }
  return undefined;
}

/** Quality hint from a URL (`1080p`, `720`, `4k`; any height written as `640p`, e.g. LinkedIn's `mp4-640p-30fp`). */
export function qualityFromUrl(url: string): string | undefined {
  const tagged = instagramTag(url);
  if (tagged?.height) return `${tagged.height}p`;
  const s = decodeSafe(url);
  const p = /(?:^|[^0-9])(2160|1440|1080|720|540|480|360|240|144)p?(?:[^0-9]|$)/i.exec(s) ?? /(?:^|[^0-9a-z])([1-9][0-9]{2,3})p(?:[^0-9a-z]|$)/i.exec(s);
  if (p) return `${p[1]}p`;
  if (/(?:^|[^a-z])(4k|uhd)(?:[^a-z]|$)/i.test(s)) return '2160p';
  return undefined;
}

/**
 * Destino: the whole file behind a player's request. Instagram's and Facebook's player ask the CDN
 * for slices (`bytestart`/`byteend` in the address): downloaded as is, the file is a slice and
 * won't play.
 */
export function wholeFileUrl(url: string): string {
  try {
    const u = new URL(url);
    let changed = false;
    for (const p of ['bytestart', 'byteend']) {
      if (u.searchParams.has(p)) {
        u.searchParams.delete(p);
        changed = true;
      }
    }
    return changed ? u.toString() : url;
  } catch {
    return url;
  }
}

/** The `video_id` an Instagram / Facebook CDN file names in `efg` (its audio track names the same). */
export function instagramVideoId(url: string): string | undefined {
  try {
    const efg = new URL(url).searchParams.get('efg');
    if (!efg) return undefined;
    const b64 = efg.replace(/-/g, '+').replace(/_/g, '/');
    const text = atob(b64 + '='.repeat((4 - (b64.length % 4)) % 4));
    return /"video_id"\s*:\s*"?(\d+)/.exec(text)?.[1];
  } catch {
    return undefined;
  }
}

/**
 * Destino: the audio track that goes with an Instagram / Facebook video track (the player loads
 * them apart; the video alone has no sound). The one naming the same video, else the latest audio
 * of the same frame.
 */
export function companionAudio(video: MediaItem, all: MediaItem[]): MediaItem | undefined {
  const tag = instagramTag(video.url);
  if (!tag || tag.audio) return undefined;
  const audios = all.filter((m) => m !== video && instagramTag(m.url)?.audio);
  if (!audios.length) return undefined;
  const id = instagramVideoId(video.url);
  const same = id ? audios.filter((a) => instagramVideoId(a.url) === id) : [];
  if (same.length) return same.sort((a, b) => b.ts - a.ts)[0];
  if (id && audios.some((a) => instagramVideoId(a.url))) return undefined; // they name other videos
  const frame = audios.filter((a) => a.frameUrl === video.frameUrl);
  return (frame.length ? frame : audios).sort((a, b) => Math.abs(a.ts - video.ts) - Math.abs(b.ts - video.ts))[0];
}

/**
 * Instagram / Facebook CDN files carry their encoding in `efg` (base64 JSON): `vencode_tag` says
 * the height (`…C3.720.dash_baseline_1_v1`, `…_1080p…`) or that the file is the audio track.
 */
export function instagramTag(url: string): { height?: number; audio?: boolean } | undefined {
  let efg: string | null;
  try {
    efg = new URL(url).searchParams.get('efg');
  } catch {
    return undefined;
  }
  if (!efg) return undefined;
  let text = '';
  try {
    const b64 = efg.replace(/-/g, '+').replace(/_/g, '/');
    text = atob(b64 + '='.repeat((4 - (b64.length % 4)) % 4));
  } catch {
    return undefined;
  }
  const tag = /"vencode_tag"\s*:\s*"([^"]+)"/.exec(text)?.[1] ?? text;
  if (/audio/i.test(tag)) return { audio: true };
  const m = /(?:^|[._-])(2160|1440|1080|720|640|540|480|360|240)(?:p)?(?=[._-]|$)/.exec(tag);
  return m ? { height: Number(m[1]) } : {};
}

/**
 * Paths of a single post / video on the video sites (`m[0]` is the canonical part). On a feed,
 * listing or profile the page URL names no single video, so yt-dlp needs the hovered post's.
 */
const POST_PATHS: RegExp[] = [
  /^\/(?:[^/]+|i(?:\/web)?)\/status(?:es)?\/\d+/, // x.com, twitter.com
  /^\/(?:r|u|user)\/[^/]+\/comments\/[a-z0-9]+/i, // reddit.com
  /^\/(?:[\w.]+\/)?(?:p|reels?|tv)\/[\w-]+/, // instagram.com
  /^\/@[^/]+\/video\/\d+/, // tiktok.com
  /^\/(?:[^/]+\/)?(?:videos|reel|posts)\/[\w.:-]+/, // facebook.com, twitch.tv/videos/<id>
  /^\/share\/[rv]\/[\w-]+/, // facebook.com share links
  /^\/shorts\/[\w-]+/, // youtube.com
  /^\/video\/[\w-]+/, // dailymotion.com, bilibili.com, ok.ru
  /^\/[^/]+\/clip\/[\w-]+/, // twitch.tv clips
  /^\/\d{5,}(?:\/[0-9a-f]{6,})?\/?$/, // vimeo.com
  /^\/watch\/[a-z]{2}\d+/, // nicovideo.jp
  /^\/v[a-z0-9]+-[\w-]+\.html/, // rumble.com
  /^\/(?:video|clip)-?\d+_\d+/, // vk.com
  /^\/talks\/[\w-]+/, // ted.com
  /^\/@[^/]+\/[^/]+:[0-9a-z]+/i, // odysee.com
  /^\/track\/[\w-]+/, // bandcamp.com
  /^\/feed\/update\/urn:li:(?:activity|ugcPost|share):\d+/, // linkedin.com (its /posts/<slug> match the pattern above)
];

const siteKey = (host: string): string => {
  const h = host.toLowerCase().replace(/^(?:www|m|mobile|old|new|web)\./, '');
  return ({ 'twitter.com': 'x.com', 'fb.watch': 'facebook.com', 'youtu.be': 'youtube.com' } as Record<string, string>)[h] ?? h;
};

/**
 * `href` (absolute or relative to `pageUrl`) as the canonical URL of a single post / video on
 * the same site as `pageUrl` (`https://x.com/nasa/status/123`), or undefined when it is
 * something else (profile, hashtag, another site, …).
 */
export function postUrl(href: string | null | undefined, pageUrl: string): string | undefined {
  if (!href) return undefined;
  let u: URL;
  let page: URL;
  try {
    page = new URL(pageUrl);
    u = new URL(href, page);
  } catch {
    return undefined;
  }
  if (!/^https?:$/.test(u.protocol) || siteKey(u.hostname) !== siteKey(page.hostname)) return undefined;
  if (/^\/watch\/?$/.test(u.pathname) && u.searchParams.get('v')) return `${u.origin}${u.pathname}?v=${encodeURIComponent(u.searchParams.get('v')!)}`;
  for (const re of POST_PATHS) {
    const m = re.exec(u.pathname);
    if (m) return `${u.origin}${m[0].replace(/\/$/, '')}`;
  }
  return undefined;
}

/**
 * LinkedIn post of a video from the attribute values of its containers, nearest first: the
 * post's `urn:li:activity:<id>` or `urn:li:ugcPost:<id>`, also inside composite ids such as
 * `urn:li:fsd_update:(urn:li:activity:<id>,MAIN_FEED,...)`. Returns `/feed/update/<urn>/`,
 * which LinkedIn serves as the public post page yt-dlp reads.
 */
export function linkedinPostPath(values: Array<string | null | undefined>): string | undefined {
  for (const v of values) {
    const m = v ? /urn:li:(activity|ugcPost):(\d{6,})/.exec(v) : null;
    if (m) return `/feed/update/urn:li:${m[1]}:${m[2]}/`;
  }
  return undefined;
}

/**
 * LinkedIn's newer feed / search / company pages: the post id sits only in the `componentkey`
 * of the post's text block, e.g. `translatable-commentary-FeTranslationUrn(contentUrnCommentUrn=null,
 * ..., contentUrnUgcPostUrn=ContentUrnUgcPostUrn(userGeneratedContentPostUrn=...(userGeneratedContentId=751...)), ...)`.
 * The variant that isn't `null` says the kind: ugcPost or share (others are skipped).
 */
export function linkedinCommentaryPath(key: string | null | undefined): string | undefined {
  if (!key) return undefined;
  const kinds = new Map([['UgcPost', 'ugcPost'], ['Share', 'share']]);
  for (const part of key.split(/(?=contentUrn\w+?Urn=)/)) {
    const m = /^contentUrn(\w+?)Urn=(?!null)([\s\S]*)$/.exec(part);
    const kind = m?.[1] ? kinds.get(m[1]) : undefined;
    const id = kind ? /\d{15,20}/.exec(m?.[2] ?? '')?.[0] : undefined;
    if (kind && id) return `/feed/update/urn:li:${kind}:${id}/`;
  }
  return undefined;
}

/** Height of a quality label (`720p` → 720), 0 when unknown. */
export function qualityHeight(q: string | undefined): number {
  return q ? Number(/^(\d+)p$/.exec(q)?.[1] ?? 0) : 0;
}

/** A URL a media element can play, with the MIME type the page declared for it. */
export interface ElementSource {
  url: string;
  type?: string;
}

/**
 * What a `<video>` / `<audio>` element itself plays: its current source, `src`, `<source>`
 * children and a `data-sources` JSON list (`[{"src": …, "type": …}]`, LinkedIn's video.js
 * players list every quality there). Absolute http(s) URLs only (no `blob:` MSE players), in
 * that order, without duplicates. Lets the in-page button offer the hovered video instead of
 * whatever else the tab loaded (ads, other posts).
 */
export function elementSources(
  el: { currentSrc?: string; src?: string; sources?: ElementSource[]; dataSources?: string | null },
  baseUrl: string,
): ElementSource[] {
  const out: ElementSource[] = [];
  const add = (raw: unknown, type?: unknown) => {
    if (typeof raw !== 'string' || !raw.trim()) return;
    let url: string;
    try {
      url = new URL(raw.trim(), baseUrl).toString();
    } catch {
      return;
    }
    if (!/^https?:$/.test(new URL(url).protocol)) return;
    const prev = out.find((s) => s.url === url);
    if (prev) {
      if (!prev.type && typeof type === 'string' && type) prev.type = type;
      return;
    }
    out.push(typeof type === 'string' && type ? { url, type } : { url });
  };
  add(el.currentSrc);
  add(el.src);
  for (const s of el.sources ?? []) add(s.url, s.type);
  if (el.dataSources) {
    try {
      const list: unknown = JSON.parse(el.dataSources);
      if (Array.isArray(list)) for (const s of list) if (s && typeof s === 'object') add((s as { src?: unknown }).src, (s as { type?: unknown }).type);
    } catch {
      /* not a JSON source list */
    }
  }
  return out;
}

function decodeSafe(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

export function humanSize(n: number | undefined): string {
  if (!n || n <= 0) return '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

/** Display name for a media URL. */
export function mediaName(url: string, kind: MediaKind): string {
  const name = filenameFromUrl(url);
  if (name) return name.length > 80 ? `${name.slice(0, 77)}…` : name;
  return kind === 'hls' ? 'HLS stream' : kind === 'dash' ? 'DASH stream' : 'media';
}

const MIME_CONTAINERS: Record<string, string> = {
  'video/mp4': 'MP4',
  'video/webm': 'WEBM',
  'video/ogg': 'OGV',
  'video/quicktime': 'MOV',
  'video/x-matroska': 'MKV',
  'audio/mp4': 'M4A',
  'audio/mpeg': 'MP3',
  'audio/webm': 'WEBA',
  'audio/ogg': 'OGG',
  'audio/aac': 'AAC',
  'audio/flac': 'FLAC',
};

/** Second menu line: the file name when the URL has a real one, else the server (CDN URLs end in IDs). */
export function mediaDetail(m: MediaItem): string {
  if (fileExtension(m.url)) return m.name;
  try {
    return new URL(m.url).hostname;
  } catch {
    return m.name;
  }
}

/** Menu label: `720p · MP4 · 5.1 MB`. */
export function mediaLabel(m: MediaItem): string {
  // Container from the extension, else from the MIME type (CDN URLs often have no extension).
  const container = fileExtension(m.url) || MIME_CONTAINERS[m.mime?.toLowerCase() ?? ''];
  const kind = m.kind === 'hls' ? 'HLS' : m.kind === 'dash' ? 'DASH' : container || (m.kind === 'audio' ? t('audio') : t('video'));
  const parts = [m.quality ?? (m.kind === 'audio' ? t('audio') : m.kind === 'hls' || m.kind === 'dash' ? t('stream') : t('video')), kind];
  const size = humanSize(m.size);
  if (size) parts.push(size);
  return parts.join(' · ');
}

/**
 * The hovered element's own sources as media items, best quality first. A source the tab has
 * already loaded keeps what the sniffer saw (size, Referer/Origin actually sent); the others
 * (e.g. qualities the player didn't pick) borrow those headers, or get the page as Referer.
 */
export function elementMedia(sources: ElementSource[], sniffed: MediaItem[], pageUrl: string): MediaItem[] {
  const byKey = new Map(sniffed.map((m) => [m.key, m]));
  const seen = sources.map((s) => byKey.get(mediaKey(s.url)));
  const headers = seen.find((m) => m?.headers)?.headers ?? (pageUrl ? { Referer: pageUrl } : undefined);
  const items = sources.map((s, i): MediaItem => {
    const hit = seen[i];
    if (hit) return hit;
    const cls = classifyMedia({ url: s.url, contentType: s.type, resourceType: 'media' }) ?? { kind: 'video', streamKind: 'direct' };
    const kind = cls.kind === 'segment' ? 'video' : cls.kind;
    const quality = qualityFromUrl(s.url);
    return {
      key: mediaKey(s.url),
      url: s.url,
      kind,
      streamKind: cls.streamKind,
      name: mediaName(s.url, kind),
      ts: Date.now(),
      ...(s.type ? { mime: s.type.split(';')[0]!.trim() } : {}),
      ...(quality ? { quality } : {}),
      ...(headers ? { headers } : {}),
    };
  });
  const unique = items.filter((m, i) => items.findIndex((x) => x.key === m.key) === i);
  // Stable: equal / unknown qualities keep the element's order (what it plays comes first).
  return unique.map((m, i) => ({ m, i })).sort((a, b) => qualityHeight(b.m.quality) - qualityHeight(a.m.quality) || a.i - b.i).map((x) => x.m);
}

/** Minimum size for progressive media to be listed (filters tracking pixels, tiny previews). */
export const MIN_DIRECT_MEDIA_BYTES = 64 * 1024;

export interface MediaItem {
  key: string;
  url: string;
  kind: MediaKind;
  streamKind: StreamKind;
  mime?: string;
  size?: number;
  name: string;
  quality?: string;
  /** Referer / Origin used by the player. */
  headers?: Record<string, string>;
  frameUrl?: string;
  ts: number;
}

/**
 * Adds a media item to a tab's list with de-duplication and segment pruning:
 * segments are dropped once a manifest is known (and not added afterwards).
 * Returns the new list and whether it changed.
 */
export function addMedia(list: MediaItem[], item: MediaItem, maxItems = 100): { list: MediaItem[]; changed: boolean } {
  const hasManifest = list.some((m) => m.kind === 'hls' || m.kind === 'dash');
  if (item.kind === 'segment' && hasManifest) return { list, changed: false };
  if (item.kind !== 'hls' && item.kind !== 'dash' && item.size !== undefined && item.size < MIN_DIRECT_MEDIA_BYTES) {
    return { list, changed: false };
  }
  const idx = list.findIndex((m) => m.key === item.key);
  if (idx >= 0) {
    const prev = list[idx]!;
    if ((item.size ?? 0) > (prev.size ?? 0)) {
      const next = list.slice();
      next[idx] = { ...prev, size: item.size };
      return { list: next, changed: true };
    }
    return { list, changed: false };
  }
  let next = list.concat(item);
  if (item.kind === 'hls' || item.kind === 'dash') next = next.filter((m) => m.kind !== 'segment');
  if (next.length > maxItems) next = next.slice(next.length - maxItems);
  return { list: next, changed: true };
}

/** Number of user-meaningful items (segments excluded). */
export function visibleMedia(list: MediaItem[]): MediaItem[] {
  return list.filter((m) => m.kind !== 'segment');
}

/**
 * One playable stream, seen through every address the site asked for it (Dragonchan12, #230).
 *
 * Sites fetch a video many times: HLS/DASH renditions beside the master (`v720.m3u8`, `n_1080.m3u8`), progressive
 * files named after their height (`post-720p.mp4`), signed variants of one file (`x.mp4?st=aa…` then `?st=bb…`).
 * A family keeps every address (each stays downloadable, headers included) and the popup shows one row for it,
 * with a picker for the rendition.
 */
export interface StreamFamily {
  /** Stable across refreshes: derived from the URLs' shape, never from whichever member leads. */
  key: string;
  /** Best first: highest quality, then largest size, then first seen. */
  ordered: MediaItem[];
  primary: MediaItem;
}

const MANIFEST_KINDS = new Set(['hls', 'dash']);
/** Trailing rendition markers (`-720p`, `_1080`, `.640p`). */
const RENDITION_TAIL = /[-_. ]?(\d{3,4})(?:p|i|k)?$/i;
/** A number a player would call a height; years (`clip-2024`) aren't. */
const isHeight = (n: number): boolean => n >= 120 && n <= 4320 && !(n >= 1950 && n <= 2099);

const dirOf = (pathname: string): string => pathname.slice(0, pathname.lastIndexOf('/'));
const baseOf = (pathname: string): string => pathname.slice(pathname.lastIndexOf('/') + 1).toLowerCase();
const stemOf = (pathname: string): string => {
  const base = baseOf(pathname);
  const dot = base.lastIndexOf('.');
  return dot > 0 ? base.slice(0, dot) : base;
};

/** Peels the height tokens off a file name: `post-720p` → core `post`, height 720. */
function nameHeight(stem: string): { core: string; height: number } {
  let core = stem;
  let height = 0;
  for (;;) {
    const m = RENDITION_TAIL.exec(core);
    if (!m) break;
    const n = Number(m[1]);
    if (!isHeight(n)) break;
    height = Math.max(height, n);
    core = core.slice(0, core.length - m[0].length);
  }
  return { core, height };
}

/** The height an item claims, from its quality, its URL or its file name. */
export function streamHeight(m: MediaItem): number {
  const fromMeta = qualityHeight(m.quality ?? qualityFromUrl(m.url));
  try {
    return Math.max(fromMeta, nameHeight(stemOf(new URL(m.url).pathname)).height);
  } catch {
    return fromMeta;
  }
}

function rank(a: MediaItem, b: MediaItem): number {
  return streamHeight(b) - streamHeight(a) || (b.size ?? 0) - (a.size ?? 0) || a.ts - b.ts;
}

/**
 * The family an item belongs to, from its URL alone (so a row keeps its key when a better rendition shows up).
 * HLS/DASH: one directory holds one stream's manifests. Files: the same directory, kind and file name without its
 * height tokens - `post-720p.mp4` joins `post-640p.mp4` and `clip.mp4?st=…` joins its re-signed copies, while
 * `clip.mp4` stays apart from `ad.mp4` and `ep-001.wav` from `ep-002.wav`.
 */
export function familyKeyOf(m: MediaItem): string | undefined {
  let u: URL;
  try {
    u = new URL(m.url);
  } catch {
    return undefined;
  }
  if (u.protocol !== 'http:' && u.protocol !== 'https:') return undefined;
  const dir = dirOf(u.pathname);
  if (MANIFEST_KINDS.has(m.kind)) return `${u.host}|${dir}|manifest`;
  const stem = stemOf(u.pathname);
  const { core, height } = nameHeight(stem);
  return `${u.host}|${dir}|${m.kind}|${height > 0 ? core : stem}`;
}

/** The popup's rows: one per stream, in the order the streams were first seen. */
export function groupStreams(items: MediaItem[]): StreamFamily[] {
  const buckets = new Map<string, MediaItem[]>();
  const order: string[] = [];
  for (const m of items) {
    const key = familyKeyOf(m) ?? `item|${m.key}`;
    const bucket = buckets.get(key);
    if (bucket) bucket.push(m);
    else {
      buckets.set(key, [m]);
      order.push(key);
    }
  }
  return order.map((key) => {
    const ordered = buckets.get(key)!.slice().sort(rank);
    return { key, ordered, primary: ordered[0]! };
  });
}

/** A rendition's name in the picker: its quality, else its height, else its file name. */
export function variantLabel(m: MediaItem): string {
  const q = m.quality ?? qualityFromUrl(m.url);
  if (q) return q;
  const h = streamHeight(m);
  if (h) return `${h}p`;
  try {
    const base = decodeURIComponent(baseOf(new URL(m.url).pathname));
    const dot = base.lastIndexOf('.');
    return dot > 0 ? base.slice(0, dot) : base;
  } catch {
    return m.name;
  }
}

/** How many rows the popup shows for a tab: the number on the toolbar icon. */
export function streamRowCount(items: MediaItem[]): number {
  return bestStreams(visibleMedia(items)).length;
}

/** Destino: a quantidade de opções que o popup mostra (as melhores; o resto não serve). */
export const BEST_COUNT = 2;

/** Só um áudio solto (a trilha de um vídeo DASH, por exemplo)? */
function audioOnly(m: MediaItem): boolean {
  return m.kind === 'audio' || /^audio\//i.test(m.mime ?? '') || !!instagramTag(m.url)?.audio;
}

/**
 * Destino: as duas melhores opções da página — maior qualidade, depois maior arquivo. Áudios
 * soltos só entram quando a página não tem vídeo nenhum.
 */
export function bestStreams(items: MediaItem[]): StreamFamily[] {
  const groups = groupStreams(items);
  const videos = groups.filter((g) => !audioOnly(g.primary));
  const pool = videos.length ? videos : groups;
  return pool.slice().sort((a, b) => biggestFirst(a.primary, b.primary)).slice(0, BEST_COUNT);
}

/**
 * Destino: as maiores primeiro — o tamanho diz mais que o nome (no Instagram o "4K" do código pode
 * ser um arquivo de 800 KB). Uma transmissão (HLS/DASH) não tem tamanho e já é a melhor que há.
 */
export function biggestFirst(a: MediaItem, b: MediaItem): number {
  const size = (m: MediaItem) => (MANIFEST_KINDS.has(m.kind) ? Number.MAX_SAFE_INTEGER : (m.size ?? 0));
  return size(b) - size(a) || rank(a, b);
}

/** Destino: as duas melhores mídias (as maiores), sem áudios soltos quando há vídeo. */
export function bestMedia(items: MediaItem[]): MediaItem[] {
  return bestStreams(items).map((g) => g.primary);
}

/** Destino: "4K · MP4 · 10,4 MB" — qualidade, formato e tamanho, sem o código do arquivo. */
export function friendlyLabel(m: MediaItem): string {
  const audio = audioOnly(m);
  const quality = audio ? t('audio') : qualityName(streamHeight(m)) || (m.quality ?? '') || t('videoWord');
  const format = formatName(m);
  return [quality, format, humanSize(m.size).replace('.', ',')].filter(Boolean).join(' · ');
}

/** Destino: a trilha de áudio do Instagram/Facebook, que o Destino junta sozinho ao vídeo. */
export function isCompanionAudio(m: MediaItem): boolean {
  return !!instagramTag(m.url)?.audio;
}

/** "4K", "Full HD 1080p", "HD 720p", "480p"… (vazio quando não se sabe). */
export function qualityName(height: number): string {
  if (height >= 2160) return '4K';
  if (height >= 1440) return '2K 1440p';
  if (height >= 1080) return 'Full HD 1080p';
  if (height >= 720) return 'HD 720p';
  return height > 0 ? `${height}p` : '';
}

/** O formato em letras grandes: MP4, WEBM, HLS, MP3… */
export function formatName(m: MediaItem): string {
  if (m.kind === 'hls') return 'HLS';
  if (m.kind === 'dash') return 'DASH';
  const sub = /\/([a-z0-9]+)/i.exec(m.mime ?? '')?.[1];
  if (sub) return (sub === 'mpeg' ? 'MP3' : sub === 'quicktime' ? 'MOV' : sub).toUpperCase();
  try {
    const ext = /\.([a-z0-9]{2,4})$/i.exec(new URL(m.url).pathname)?.[1];
    if (ext) return ext.toUpperCase();
  } catch {
    // sem extensão
  }
  return '';
}
