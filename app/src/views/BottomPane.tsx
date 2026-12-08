import { type ReactNode, useEffect, useRef, useState } from "react";
import { IconButton } from "../components/IconButton";
import { useItemDetails } from "../components/useItemDetails";
import { ConnectionLanes, FileMap, PeerLanes, PieceMap, ProgressBar, SegmentBlocks, SegmentLegend, SpeedChart } from "../components/Visuals";
import { useActivity } from "../lib/activity";
import { Icon } from "../design/icons";
import { actions } from "../lib/actions";
import { formatBytes, formatClock, formatDate, formatDuration, formatSpeed } from "../lib/format";
import { getLocale, t, tk } from "../lib/i18n";
import { fullPath } from "../lib/paths";
import { bytesLine, displayName, formatPct, progressOf, statusView } from "../lib/present";
import { Ring } from "../lib/ring";
import { useApp, useCategoriesShown } from "../lib/store";
import type { ItemDetails } from "../lib/types";
import { openUrl } from "../lib/links";
import { attempt, toast, useUi } from "../lib/ui";
import { formatRange, ltr } from "../lib/videoPart";
import { copyText } from "../lib/win";

const TABS = [
  { id: "info", label: tk("Details"), icon: "info" },
  { id: "progress", label: tk("Progress"), icon: "grid" },
  { id: "connections", label: tk("Connections"), icon: "activity" },
  { id: "files", label: tk("Files"), icon: "folder" },
  { id: "speed", label: tk("Speed chart"), icon: "stats" },
  { id: "log", label: tk("Activity log"), icon: "list" },
] as const;

/** Collapsible pane under the list showing the focused download (C-style engineering view). */
export function BottomPane() {
  const open = useUi((s) => s.bottomOpen);
  const tab = useUi((s) => s.bottomTab);
  const height = useUi((s) => s.bottomHeight);
  const focus = useApp((s) => s.selection[s.selection.length - 1] ?? null);
  const item = useApp((s) => (focus ? s.items[focus] : undefined));
  const needsDetails = tab === "connections" || tab === "speed" || tab === "progress";
  const details = useItemDetails(item && item.status !== "completed" && needsDetails ? focus : null, 500, open);

  const startResize = (e: React.PointerEvent) => {
    e.preventDefault();
    const y0 = e.clientY;
    const h0 = height;
    const max = Math.max(180, window.innerHeight - 320);
    const move = (ev: PointerEvent) => useUi.getState().setBottom({ bottomHeight: Math.min(max, Math.max(150, h0 - (ev.clientY - y0))) });
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("is-resizing-v");
    };
    document.body.classList.add("is-resizing-v");
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  // The pane only appears for a selection; with nothing selected the list gets the room.
  if (!open || !item) return null;
  return (
    <section className="pane" aria-label={t("Selected download")}>
      <div className="pane__resize" onPointerDown={startResize} aria-hidden="true" />
      <div className="pane__tabs" role="tablist">
        {TABS.map((x) => (
          <button key={x.id} type="button" role="tab" aria-selected={tab === x.id} className={`pane__tab${tab === x.id ? " on" : ""}`} onClick={() => useUi.getState().setBottom({ bottomTab: x.id })}>
            <Icon name={x.icon} size={13} strokeWidth={2} />
            {x.id === "connections" && item.kind === "torrent" ? t("Peers") : t(x.label)}
          </button>
        ))}
        <span className="spacer" />
        <span className="pane__file">
          <span className="ellipsis">{item.fileName}</span>
          {details?.torrent ? (
            <span className="badge badge--accent">
              {t("Peers")} {details.torrent.peers.length}
            </span>
          ) : details?.segments.length ? (
            <span className="badge badge--accent">{t("{count} conn", { count: details.segments.filter((s) => s.state === "active").length })}</span>
          ) : null}
        </span>
        <IconButton icon="external" size={15} label={t("Open details window")} onClick={() => actions.details(item.id)} />
        <IconButton icon="chevron-down" size={15} label={t("Hide pane")} onClick={() => useUi.getState().setBottom({ bottomOpen: false })} />
      </div>
      <div className="pane__body">
        {tab === "connections" ? (
          <ConnectionsTab details={details} done={item.status === "completed"} />
        ) : tab === "speed" ? (
          <SpeedTab details={details} id={item.id} />
        ) : tab === "progress" ? (
          <ProgressTab details={details} id={item.id} />
        ) : tab === "files" ? (
          <FilesTab id={item.id} />
        ) : tab === "log" ? (
          <LogTab id={item.id} />
        ) : (
          <InfoTab id={item.id} />
        )}
      </div>
    </section>
  );
}

function ConnectionsTab({ details, done }: { details: ItemDetails | null; done: boolean }) {
  if (done) return <p className="pane__hint">{t("Download complete — no open connections.")}</p>;
  if (!details) return <p className="pane__hint">{t("Loading…")}</p>;
  // A torrent has no segments: its pieces come from many peers at once (#176).
  if (details.item.kind === "torrent") {
    const pieces = details.torrent?.pieces;
    return (
      <div className="pane__conn">
        <div className="pane__map">
          <span>{t("File map")}</span>
          <PieceMap pieces={pieces} />
          <span className="tnum">{pieces ? t("Pieces {done} / {total}", { done: pieces.done, total: pieces.total }) : "—"}</span>
        </div>
        <PeerLanes peers={details.torrent?.peers ?? []} max={24} />
      </div>
    );
  }
  const size = details.item.size ?? 0;
  const unit = details.item.kind === "hls" || details.item.kind === "dash" ? "segments" : "bytes";
  return (
    <div className="pane__conn">
      <div className="pane__map">
        <span>{t("File map")}</span>
        <FileMap segments={details.segments} size={size} unit={unit} />
        <span className="tnum">{t("{count} segments", { count: details.segments.length })}</span>
      </div>
      <ConnectionLanes segments={details.segments} unit={unit} />
    </div>
  );
}

function SpeedTab({ details, id }: { details: ItemDetails | null; id: string }) {
  const progress = useApp((s) => s.progress[id]);
  const ring = useRef(new Ring(120));
  const [, force] = useState(0);
  // Seed with the core's history, then append live progress samples.
  useEffect(() => {
    ring.current = new Ring(120);
  }, [id]);
  useEffect(() => {
    if (details && ring.current.size === 0) details.speedHistory.slice(-120).forEach((v) => ring.current.push(v));
  }, [details]);
  useEffect(() => {
    if (progress) {
      ring.current.push(progress.speed);
      force((n) => n + 1);
    }
  }, [progress]);
  const samples = ring.current.values();
  const avg = samples.length ? samples.reduce((a, b) => a + b, 0) / samples.length : 0;
  return (
    <div className="pane__speed">
      <SpeedChart samples={samples} height={140} />
      <div className="sstats">
        <Stat k={t("Now")} v={formatSpeed(progress?.speed)} />
        <Stat k={t("Average")} v={formatSpeed(avg)} />
        <Stat k={t("Peak")} v={formatSpeed(ring.current.max())} />
        <Stat k={t("Time left")} v={formatDuration(progress?.etaSecs)} />
      </div>
    </div>
  );
}

const Stat = ({ k, v }: { k: string; v: ReactNode }) => (
  <div className="sstat">
    <div className="k">{k}</div>
    <div className="v tnum">{v}</div>
  </div>
);

function InfoTab({ id }: { id: string }) {
  const item = useApp((s) => s.items[id]);
  const progress = useApp((s) => s.progress[id]);
  const cat = useApp((s) => s.categories.find((c) => c.id === item?.category)?.name);
  const queue = useApp((s) => s.queues.find((q) => q.id === item?.queueId)?.name);
  const showCats = useCategoriesShown();
  if (!item) return null;
  const p = progressOf(item, progress);
  // [label, value, text to copy, the value is a web page to open (#224)]
  const rows: [string, ReactNode, string?, boolean?][] = [
    [t("Address"), item.url, item.url],
    ...(item.finalUrl && item.finalUrl !== item.url ? ([[t("Final address"), item.finalUrl, item.finalUrl]] as [string, ReactNode, string][]) : []),
    // The page the download came from (#224).
    ...(item.referer && item.referer !== item.url ? ([[t("Source page"), item.referer, item.referer, true]] as [string, ReactNode, string, boolean][]) : []),
    [t("Saved to"), fullPath(item.saveDir, item.fileName), fullPath(item.saveDir, item.fileName)],
    ...(item.media?.section
      ? ([[t("Part of the video"), `${ltr(formatRange(item.media.section))} · ${formatClock(item.media.section.end - item.media.section.start)}`]] as [string, ReactNode][])
      : []),
    [t("Status"), statusView(item, progress).detail],
    [t("Size"), t("{done} of {total}", { done: formatBytes(p.done), total: formatBytes(p.total) })],
    [t("Resume"), item.resumable === false ? t("Not supported — restarts from zero") : item.resumable ? t("Supported") : t("Unknown")],
    ...(showCats ? ([[t("Category"), displayName(cat ?? item.category)]] as [string, ReactNode][]) : []),
    [t("Queue"), queue ? displayName(queue) : "—"],
    [t("Connections"), String(item.connections)],
    [t("Speed limit"), item.speedLimit ? `${formatBytes(item.speedLimit)}/s` : t("None")],
    [t("Added"), formatDate(item.addedAt)],
    [t("Finished"), formatDate(item.finishedAt)],
    [t("Checksum"), item.checksum || "—"],
    ...(item.description ? ([[t("Description"), item.description]] as [string, ReactNode][]) : []),
  ];
  return (
    <dl className="kv">
      {rows.map(([k, v, copy, page]) => (
        <div key={k} className="kv__row">
          <dt>{k}</dt>
          <dd className={copy ? "t-mono selectable" : "selectable"}>
            {v}
            {page && copy && /^https?:\/\//i.test(copy) && (
              <button type="button" className="kv__copy" aria-label={t("Open in browser")} data-tip={t("Open in browser")} onClick={() => void attempt(openUrl(copy))}>
                <Icon name="external" size={13} />
              </button>
            )}
            {copy && (
              <button type="button" className="kv__copy" aria-label={t("Copy {field}", { field: k })} data-tip={t("Copy")} onClick={() => void copyText(copy)}>
                <Icon name="copy" size={13} />
              </button>
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}

// ---------------------------------------------------------------------------------------
// Destino Downloader: abas Progresso, Arquivos e Registro

function ProgressTab({ details, id }: { details: ItemDetails | null; id: string }) {
  const item = useApp((s) => s.items[id]);
  const progress = useApp((s) => s.progress[id]);
  if (!item) return null;
  const p = progressOf(item, progress);
  const sv = statusView(item, progress);
  const done = item.status === "completed";
  const torrent = item.kind === "torrent";
  const byteMap = !torrent && item.kind !== "hls" && item.kind !== "dash";
  return (
    <div className="dd-progress">
      <div className="dd-progress__top">
        <span className="dd-progress__pct tnum">{formatPct(p.pct)}</span>
        <div className="dd-progress__bar">
          <ProgressBar value={p.fraction} state={sv.bar} size="thick" label={t("{name} progress", { name: item.fileName })} />
          <span className="tnum">{bytesLine(item, progress)}</span>
        </div>
      </div>
      <div className="dd-progress__stats">
        <div><span>{t("Speed")}</span><b className="tnum">{progress?.speed ? formatSpeed(progress.speed) : "—"}</b></div>
        <div><span>{t("Time left")}</span><b className="tnum">{progress?.etaSecs != null && !done ? formatDuration(progress.etaSecs) : "—"}</b></div>
        <div><span>{t("Connections")}</span><b className="tnum">{progress?.connections ? (torrent ? String(progress.connections) : `${progress.connections}/${Math.max(progress.connections, item.connections)}`) : "—"}</b></div>
        <div><span>{t("Can resume?")}</span><b className={item.resumable === false ? "text-warning" : "text-success"}>{item.resumable === false ? t("No") : item.resumable ? t("Yes") : t("Unknown")}</b></div>
      </div>
      {torrent ? (
        <div className="pane__map">
          <span>{t("File map")}</span>
          <PieceMap pieces={details?.torrent?.pieces} />
        </div>
      ) : byteMap ? (
        <>
          <span className="dd-progress__maplabel">{t("File map — each block is downloaded by one connection at the same time")}</span>
          <SegmentBlocks segments={details?.segments ?? []} size={item.size ?? 0} done={done} />
          <SegmentLegend />
        </>
      ) : (
        <div className="pane__map">
          <span>{t("File map")}</span>
          <FileMap segments={details?.segments ?? []} size={item.size ?? 0} unit="segments" />
        </div>
      )}
    </div>
  );
}

function FilesTab({ id }: { id: string }) {
  const item = useApp((s) => s.items[id]);
  const gone = useApp((s) => !!s.missing[id]);
  if (!item) return null;
  const path = fullPath(item.saveDir, item.fileName);
  const done = item.status === "completed";
  return (
    <div className="dd-files">
      <table className="dd-files__table">
        <thead>
          <tr>
            <th>{t("File")}</th>
            <th>{t("Size")}</th>
            <th>{t("Destination")}</th>
            <th>{t("Situation")}</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td className="selectable">{item.fileName}</td>
            <td className="tnum">{formatBytes(item.size)}</td>
            <td className="selectable t-mono" title={path}>{item.saveDir}</td>
            <td>{done ? (gone ? t("File missing") : t("Saved file")) : item.kind === "torrent" ? t("Torrent folder") : t("Being written")}</td>
          </tr>
        </tbody>
      </table>
      <div className="dd-files__actions">
        <button type="button" className="btn btn--sm" disabled={!done || gone} onClick={() => actions.open(item.id)}>
          <Icon name="open-file" size={14} /> {t("Open file")}
        </button>
        <button type="button" className="btn btn--sm" onClick={() => actions.reveal(item.id)}>
          <Icon name="folder-open" size={14} /> {t("Open folder")}
        </button>
        <button type="button" className="btn btn--sm btn--ghost" onClick={() => void copyText(path).then((ok) => ok && toast(t("Path copied"), { kind: "success", ms: 1600 }))}>
          <Icon name="copy" size={14} /> {t("Copy path")}
        </button>
      </div>
    </div>
  );
}

function LogTab({ id }: { id: string }) {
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
