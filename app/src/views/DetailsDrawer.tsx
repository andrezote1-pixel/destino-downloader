// Destino Downloader 1.1 — gaveta de detalhes à direita da lista. Abre com duplo clique num
// download (ou "Detalhes" no menu) e mostra só o que ajuda: quanto falta, as partes do arquivo,
// onde ele fica e o registro do que aconteceu. Sem gráfico de velocidade e sem lista de fontes.

import { type ReactNode, useEffect, useState } from "react";
import { IconButton } from "../components/IconButton";
import { useItemDetails } from "../components/useItemDetails";
import { FileTile, FileMap, PieceMap, SegmentBlocks } from "../components/Visuals";
import { Icon } from "../design/icons";
import { actions } from "../lib/actions";
import { api } from "../lib/api";
import { Checkbox } from "../components/Controls";
import { useActivity } from "../lib/activity";
import { decimal, formatBytes, formatDate, formatDuration, formatSpeed } from "../lib/format";
import { getLocale, t, tk } from "../lib/i18n";
import { openUrl } from "../lib/links";
import { fullPath } from "../lib/paths";
import { afterPhrase, canFindSubtitle, canPause, canWatch, formatPct, phraseOf, progressOf, torrentHealth } from "../lib/present";
import type { PostAction } from "../lib/types";
import { useApp } from "../lib/store";
import { attempt, toast, useUi } from "../lib/ui";
import { copyText } from "../lib/win";

const TABS = [
  { id: "summary", label: tk("Summary") },
  { id: "files", label: tk("Files") },
  { id: "log", label: tk("Activity log") },
] as const;
type Tab = (typeof TABS)[number]["id"];

export function DetailsDrawer() {
  const id = useUi((s) => s.drawer);
  const item = useApp((s) => (id ? s.items[id] : undefined));
  const [tab, setTab] = useState<Tab>("summary");
  useEffect(() => setTab("summary"), [id]);
  // Fecha sozinha se o download sair da lista.
  useEffect(() => {
    if (id && !item) useUi.getState().closeDrawer();
  }, [id, item]);
  useEffect(() => {
    if (!id) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !useUi.getState().dialog && !useUi.getState().sheet) useUi.getState().closeDrawer();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [id]);
  if (!id || !item) return null;
  return (
    <aside className="dd-drawer" aria-label={t("Download details")}>
      <div className="dd-drawer__head">
        <span className="dd-drawer__tile">
          <FileTile item={item} size={22} thumbWidth={40} />
        </span>
        <div className="dd-drawer__title">
          <div className="dd-drawer__name selectable" title={item.fileName}>
            {item.fileName}
          </div>
          <div className="dd-drawer__sub">{[item.kind === "torrent" ? t("Torrent") : null, formatBytes(item.size) || null].filter(Boolean).join(" · ")}</div>
        </div>
        <IconButton icon="close" size={17} label={t("Close")} onClick={() => useUi.getState().closeDrawer()} />
      </div>
      <div className="dd-drawer__tabs" role="tablist">
        {TABS.map((x) => (
          <button key={x.id} type="button" role="tab" aria-selected={tab === x.id} className={tab === x.id ? "on" : undefined} onClick={() => setTab(x.id)}>
            {t(x.label)}
          </button>
        ))}
      </div>
      <div className="dd-drawer__body">{tab === "summary" ? <Summary id={item.id} /> : tab === "files" ? <Files id={item.id} /> : <Log id={item.id} />}</div>
      <Footer id={item.id} />
    </aside>
  );
}

function Stat({ k, v, tone }: { k: string; v: ReactNode; tone?: string }) {
  return (
    <div className="dd-stat">
      <span>{k}</span>
      <b className={`tnum${tone ? ` text-${tone}` : ""}`}>{v}</b>
    </div>
  );
}

function Summary({ id }: { id: string }) {
  const item = useApp((s) => s.items[id]);
  const progress = useApp((s) => s.progress[id]);
  const queues = useApp((s) => s.queues);
  const done = item?.status === "completed";
  const details = useItemDetails(item && !done ? id : null, 700, true);
  if (!item) return null;
  const status = progress?.status ?? item.status;
  const live = status === "downloading";
  const torrent = item.kind === "torrent";
  const p = progressOf(item, progress);
  const health = torrent && live ? torrentHealth(progress?.connections ?? 0) : null;
  const byteMap = !torrent && item.kind !== "hls" && item.kind !== "dash";
  // [rótulo, valor, texto para copiar, é uma página para abrir]
  const rows: [string, string, string?, boolean?][] = [
    [t("Folder"), item.saveDir, fullPath(item.saveDir, item.fileName)],
    [t("Address"), item.url, item.url],
    ...(item.referer && item.referer !== item.url ? ([[t("Source page"), item.referer, item.referer, true]] as [string, string, string, boolean][]) : []),
    [t("Added"), formatDate(item.addedAt)],
    ...(done ? ([[t("Finished"), formatDate(item.finishedAt)]] as [string, string][]) : []),
    ...(!done ? ([[t("Can resume later?"), item.resumable === false ? t("No — it restarts from zero") : item.resumable ? t("Yes") : t("Unknown")]] as [string, string][]) : []),
  ];
  return (
    <>
      <p className="dd-drawer__phrase">{phraseOf(item, progress, queues)}</p>
      <div className="dd-stats">
        <Stat k={t("Downloaded")} v={done ? formatBytes(p.total ?? p.done) : `${formatBytes(p.done)} · ${formatPct(p.pct)}`} />
        <Stat k={t("Speed")} v={live && progress?.speed ? formatSpeed(progress.speed) : "—"} />
        <Stat k={t("Time left")} v={live && progress?.etaSecs != null ? formatDuration(progress.etaSecs) : "—"} />
        {health ? (
          <Stat k={t("Situation")} v={health.text.split(":")[0]} tone={health.tone} />
        ) : (
          <Stat k={t("Connections")} v={live && progress?.connections ? String(progress.connections) : "—"} />
        )}
      </div>
      {health && (
        <p className={`dd-health dd-health--${health.tone} dd-health--block`}>
          {health.text}
          {health.tone === "danger" ? ` — ${t("it continues when someone with the file shows up.")}` : ""}
        </p>
      )}
      {!done && (
        <div className="dd-drawer__map">
          <span className="dd-drawer__label">{t("Parts of the file")}</span>
          {torrent ? (
            <PieceMap pieces={details?.torrent?.pieces} />
          ) : byteMap ? (
            <SegmentBlocks segments={details?.segments ?? []} size={item.size ?? 0} done={done} rows={3} cols={32} />
          ) : (
            <FileMap segments={details?.segments ?? []} size={item.size ?? 0} unit="segments" />
          )}
        </div>
      )}
      <ExtraPanel id={id} />
      <dl className="dd-kv">
        {rows.map(([k, v, copy, page]) => (
          <div key={k}>
            <dt>{k}</dt>
            <dd className="selectable" title={v}>
              <span className="ellipsis">{v}</span>
              {page && copy && /^https?:\/\//i.test(copy) && (
                <button type="button" className="kv__copy" aria-label={t("Open in browser")} data-tip={t("Open in browser")} onClick={() => void attempt(openUrl(copy))}>
                  <Icon name="external" size={13} />
                </button>
              )}
              {copy && (
                <button type="button" className="kv__copy" aria-label={t("Copy {field}", { field: k })} data-tip={t("Copy")} onClick={() => void copyText(copy).then((ok) => ok && toast(t("Copied"), { kind: "success", ms: 1400 }))}>
                  <Icon name="copy" size={13} />
                </button>
              )}
            </dd>
          </div>
        ))}
      </dl>
    </>
  );
}

/** Destino: watch, download in order, finish action, unpacking and sharing. */
function ExtraPanel({ id }: { id: string }) {
  const item = useApp((s) => s.items[id]);
  if (!item) return null;
  const done = item.status === "completed";
  const x = item.extra ?? {};
  const action = x.onComplete?.type ?? "none";
  const archive = /\.(zip|7z|rar|001)$/i.test(item.fileName);
  const seed = x.seeding;
  const finishOptions: [string, string][] = [
    ["none", t("Nothing")],
    ["shutdown", t("Shut down the computer")],
    ["sleep", t("Sleep")],
    ["hibernate", t("Hibernate")],
    ["lock", t("Lock the computer")],
    ["exit", t("Close Destino")],
    ["sound", t("Play a sound")],
  ];
  const setAction = (v: string) =>
    void attempt(api.setFinishAction([id], v === "none" ? null : ({ type: v } as PostAction)), t("Could not change the download"));
  const watch = canWatch(item);
  const subs = canFindSubtitle(item);
  if (done && !archive && !seed && !watch && !subs) return null;
  return (
    <div className="dd-extra">
      {watch && (
        <div className="dd-extra__row">
          <button type="button" className="btn btn--sm btn--primary" onClick={() => void actions.watch(id)}>
            <Icon name="play" size={14} /> {t("Watch now")}
          </button>
          {!done && (
            <Checkbox checked={!!x.sequential} onChange={(on) => void attempt(api.setSequential([id], on), t("Could not change the download"))} label={t("Download in order")}>
              {t("Download in order")}
            </Checkbox>
          )}
        </div>
      )}
      {!done && (
        <label className="dd-extra__row">
          <span className="dd-drawer__label">{t("When this download finishes")}</span>
          <select className="dd-extra__select" value={action} onChange={(e) => setAction(e.target.value)}>
            {finishOptions.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </select>
        </label>
      )}
      {done && archive && (
        <div className="dd-extra__row">
          <span className="dd-drawer__label">{t("Unpacking")}</span>
          <span className="ellipsis">{afterPhrase({ ...item, extra: { extract: x.extract } }) ?? t("not unpacked")}</span>
          {x.extract?.dir && x.extract.state === "done" ? (
            <button type="button" className="dd-link" onClick={() => void attempt(api.revealPath(x.extract!.dir!))}>
              {t("Open folder")}
            </button>
          ) : (
            x.extract?.state !== "running" && (
              <button type="button" className="dd-link" onClick={() => actions.unpack(id)}>
                {x.extract?.state === "password" ? t("Enter password") : t("Unpack now")}
              </button>
            )
          )}
        </div>
      )}
      {done && x.music && x.tags && (
        <div className="dd-extra__row">
          <span className="dd-drawer__label">{t("Song")}</span>
          <span className="ellipsis">
            {x.tags.state === "done"
              ? [x.tags.artist, x.tags.title, x.tags.album, x.tags.year].filter(Boolean).join(" · ")
              : x.tags.state === "searching"
                ? t("looking for the cover and details")
                : t("not found in the catalogues: kept as it came")}
          </span>
        </div>
      )}
      {subs && (
        <div className="dd-extra__row">
          <span className="dd-drawer__label">{x.music ? t("Lyrics") : t("Subtitle")}</span>
          <span className="ellipsis">{(x.subtitle && afterPhrase({ ...item, extra: { subtitle: x.subtitle } })) ?? t("not looked for yet")}</span>
          {x.subtitle?.state !== "searching" && (
            <button type="button" className="dd-link" onClick={() => void attempt(api.findSubtitle(id), t("Could not look for the subtitle"))}>
              {x.subtitle ? t("Look again") : x.music ? t("Find the lyrics") : t("Find a Portuguese subtitle")}
            </button>
          )}
        </div>
      )}
      {seed && (
        <div className="dd-extra__row">
          <span className="dd-drawer__label">{t("Sharing")}</span>
          <span className="ellipsis">
            {seed.active
              ? t("↑ {speed} · {sent} sent · ratio {ratio} · {count} peers", {
                  speed: formatSpeed(seed.uploadSpeed),
                  sent: formatBytes(seed.uploaded),
                  ratio: decimal(seed.ratio.toFixed(2)),
                  count: seed.peers,
                })
              : seed.stopped === "ratio"
                ? t("Stopped at the ratio set in Settings ({sent} sent)", { sent: formatBytes(seed.uploaded) })
                : seed.stopped === "time"
                  ? t("Stopped after the time set in Settings ({sent} sent)", { sent: formatBytes(seed.uploaded) })
                  : t("Stopped ({sent} sent)", { sent: formatBytes(seed.uploaded) })}
          </span>
          {seed.active && (
            <button type="button" className="dd-link" onClick={() => void attempt(api.stopSeeding(id), t("Could not change the download"))}>
              {t("Stop sharing")}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function Files({ id }: { id: string }) {
  const item = useApp((s) => s.items[id]);
  const gone = useApp((s) => !!s.missing[id]);
  if (!item) return null;
  const path = fullPath(item.saveDir, item.fileName);
  const done = item.status === "completed";
  return (
    <div className="dd-drawer__files">
      <div className="dd-filecard">
        <Icon name="file" size={18} />
        <div>
          <div className="selectable">{item.fileName}</div>
          <small>
            {formatBytes(item.size)} · {done ? (gone ? t("File missing") : t("Saved file")) : item.kind === "torrent" ? t("Torrent folder") : t("Being written")}
          </small>
        </div>
      </div>
      <p className="dd-drawer__path selectable t-mono">{path}</p>
      <div className="dd-drawer__btns">
        <button type="button" className="btn btn--sm" disabled={!done || gone} onClick={() => actions.open(item.id)}>
          <Icon name="open-file" size={14} /> {t("Open file")}
        </button>
        <button type="button" className="btn btn--sm btn--ghost" onClick={() => void copyText(path).then((ok) => ok && toast(t("Path copied"), { kind: "success", ms: 1600 }))}>
          <Icon name="copy" size={14} /> {t("Copy path")}
        </button>
      </div>
    </div>
  );
}

function Log({ id }: { id: string }) {
  const entries = useActivity((s) => s.log[id]);
  const item = useApp((s) => s.items[id]);
  const list = entries ?? [];
  return (
    <div className="dd-log" role="log">
      {item && (
        <div className="dd-log__row dd-log__row--info">
          <time>{formatDate(item.addedAt)}</time>
          <span>{t("Added to the list · {folder}", { folder: item.saveDir })}</span>
        </div>
      )}
      {list.map((e, i) => (
        <div key={i} className={`dd-log__row dd-log__row--${e.kind}`}>
          <time>{new Date(e.at).toLocaleTimeString(getLocale(), { hour: "2-digit", minute: "2-digit", second: "2-digit" })}</time>
          <span>{e.text}</span>
        </div>
      ))}
      {!list.length && <p className="pane__hint">{t("What happens to this download while the program is open shows up here.")}</p>}
    </div>
  );
}

function Footer({ id }: { id: string }) {
  const item = useApp((s) => s.items[id]);
  const progress = useApp((s) => s.progress[id]);
  if (!item) return null;
  const status = progress?.status ?? item.status;
  const done = status === "completed";
  return (
    <div className="dd-drawer__foot">
      {!done &&
        (canPause(status) ? (
          <button type="button" className="btn btn--sm" onClick={() => actions.pause([id])}>
            <Icon name="pause" size={14} /> {t("Pause")}
          </button>
        ) : (
          <button type="button" className="btn btn--sm" onClick={() => actions.resume([id])}>
            <Icon name="resume" size={14} /> {t("Resume")}
          </button>
        ))}
      {done && (
        <button type="button" className="btn btn--sm btn--primary" onClick={() => actions.open(id)}>
          <Icon name="open-file" size={14} /> {t("Open")}
        </button>
      )}
      <button type="button" className="btn btn--sm" onClick={() => actions.reveal(id)}>
        <Icon name="folder-open" size={14} /> {t("Open folder")}
      </button>
      <span className="spacer" />
      <IconButton icon="delete" size={16} label={t("Delete")} onClick={() => actions.requestDelete([id])} />
    </div>
  );
}
