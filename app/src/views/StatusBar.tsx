import { useEffect, useMemo, useState } from "react";
import { Icon } from "../design/icons";
import { openMenuAt } from "../components/MenuHost";
import { patchSettings } from "../lib/actions";
import { api } from "../lib/api";
import { formatBytes, formatSpeed } from "../lib/format";
import { t, tr } from "../lib/i18n";
import { displayName } from "../lib/present";
import { isActive, useApp } from "../lib/store";
import { useUi } from "../lib/ui";

/** Destino Downloader: barra de status com dados reais (contagens, velocidade, limite, disco,
 *  navegador e próxima tarefa agendada). */
export function StatusBar() {
  const speed = useApp((s) => Object.values(s.progress).reduce((sum, p) => sum + (p.speed || 0), 0));
  const items = useApp((s) => s.items);
  const queues = useApp((s) => s.queues);
  const limiter = useApp((s) => s.settings?.downloads.speedLimiterEnabled ?? false);
  const limit = useApp((s) => s.settings?.downloads.speedLimit ?? 0);
  const proxy = useApp((s) => s.settings?.proxy);
  const dir = useApp((s) => s.settings?.downloads.defaultDir ?? "");
  const bottomOpen = useUi((s) => s.bottomOpen);
  const [free, setFree] = useState<number | null>(null);
  const [next, setNext] = useState<[string, string | null][]>([]);
  const [integration, setIntegration] = useState<"ok" | "closed" | "off" | null>(null);

  const c = useMemo(() => {
    let total = 0;
    let active = 0;
    let paused = 0;
    let queued = 0;
    let uploading = 0;
    for (const i of Object.values(items)) {
      if (i.trashed) continue;
      total++;
      if (isActive(i.status)) active++;
      else if (i.status === "paused" || i.status === "idle") paused++;
      else if (i.status === "queued") queued++;
      if (i.kind === "torrent" && i.status === "completed") uploading++;
    }
    return { total, active, paused, queued, uploading };
  }, [items]);

  useEffect(() => {
    const loadIntegration = () =>
      void api.integrationStatus().then(
        (s) => setIntegration(s.extensionConnected ? "ok" : s.lastSeen ? "closed" : "off"),
        () => setIntegration(null),
      );
    loadIntegration();
    const timer = window.setInterval(loadIntegration, 30_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!dir) return;
    const load = () => {
      void api.freeSpace(dir).then(setFree, () => setFree(null));
      void api.nextScheduleRuns().then(setNext, () => setNext([]));
    };
    load();
    const timer = window.setInterval(load, 60_000);
    return () => window.clearInterval(timer);
  }, [dir, queues]);

  const upcoming = next.find(([, at]) => at);
  const upcomingQueue = upcoming && queues.find((q) => q.id === upcoming[0]);

  return (
    <footer className="statusbar dd-status">
      <span className="sb">
        <Icon name="all" size={13} strokeWidth={2} />
        {tr("{total} downloads ({active} downloading, {paused} paused)", { total: <b>{c.total}</b>, active: <b>{c.active}</b>, paused: <b>{c.paused}</b> })}
      </span>
      <span className="sb sb--speed" data-tip={t("Total download speed")}>
        <Icon name="arrow-down" size={13} strokeWidth={2.4} />
        {tr("Total speed: {speed}", { speed: <b className="tnum">{speed ? formatSpeed(speed) : `0 B/s`}</b> })}
      </span>
      {c.uploading > 0 && (
        <span className="sb" data-tip={t("Finished torrents being shared")}>
          <Icon name="arrow-up" size={13} strokeWidth={2.4} />
          {t("{count} sharing", { count: c.uploading })}
        </span>
      )}
      <span className="spacer" />
      {upcoming && upcomingQueue && (
        <span className="sb" data-tip={t("Next scheduled start")}>
          <Icon name="status-scheduled" size={13} strokeWidth={2} />
          {tr("Next: {queue} at {time}", { queue: displayName(upcomingQueue.name), time: <b>{upcoming[1]?.slice(-5)}</b> })}
        </span>
      )}
      {proxy && (proxy.address.trim() || proxy.mode === "none") && (
        <button type="button" className="sb sb--btn" onClick={(e) => openProxyMenu(e.currentTarget)} data-tip={t("Proxy")}>
          <Icon name="proxy" size={13} strokeWidth={2} />
          {tr("Proxy {value}", { value: <b>{proxyLabel(proxy.mode)}</b> })}
        </button>
      )}
      <button type="button" className="sb sb--btn" onClick={(e) => openLimitMenu(e.currentTarget)} data-tip={t("Speed limit")} data-kbd="Ctrl L">
        <Icon name="speed-limiter" size={13} strokeWidth={2} />
        {tr("Limit: {value}", { value: <b>{limiter ? `${formatBytes(limit)}/s` : t("no limit")}</b> })}
      </button>
      {free != null && (
        <span className="sb" data-tip={dir}>
          <Icon name="hard-drive" size={13} strokeWidth={2} />
          {tr("Free space: {size}", { size: <b>{formatBytes(free)}</b> })}
        </span>
      )}
      <button
        type="button"
        className={`sb sb--btn ${integration === "ok" ? "ok" : integration === "off" ? "warn" : ""}`}
        onClick={() => useUi.getState().openSheet({ kind: "settings", section: "browser" })}
        data-tip={t("Browser integration")}
      >
        <Icon name="browser" size={13} strokeWidth={2} />
        {integration === "ok" ? t("Browser connected") : integration === "closed" ? t("Browser closed") : integration === "off" ? t("Browser not connected") : "…"}
      </button>
      <button
        type="button"
        className="sb sb--btn"
        aria-label={bottomOpen ? t("Hide details pane") : t("Show details pane")}
        data-tip={bottomOpen ? t("Hide details pane") : t("Show details pane")}
        onClick={() => useUi.getState().setBottom({ bottomOpen: !bottomOpen })}
      >
        <Icon name={bottomOpen ? "chevron-down" : "chevron-up"} size={13} strokeWidth={2} />
      </button>
    </footer>
  );
}

const DEFAULT_PRESETS = [10 << 20, 2 << 20, 256 << 10];

/** The Limit button's menu: no limit, or one of the quick limits set in Settings › Speed & queues
 * (the slowest is a "snail mode" that keeps downloads going without taking the line). */
function openLimitMenu(el: HTMLElement) {
  const d = useApp.getState().settings?.downloads;
  if (!d) return;
  const presets = d.speedPresets?.filter((v) => v > 0).length ? d.speedPresets.filter((v) => v > 0) : DEFAULT_PRESETS;
  // The limit set in Settings stays on the list when it isn't one of them.
  const limits = [...new Set([...presets, d.speedLimit].filter((v) => v > 0))].sort((a, b) => b - a);
  const pick = (limit: number | null) =>
    void patchSettings({ downloads: limit == null ? { speedLimiterEnabled: false } : { speedLimit: limit, speedLimiterEnabled: true } });
  openMenuAt(el, [
    { label: t("No limit"), checked: !d.speedLimiterEnabled, onSelect: () => pick(null) },
    ...limits.map((v) => ({ label: `${formatBytes(v)}/s`, checked: d.speedLimiterEnabled && d.speedLimit === v, onSelect: () => pick(v) })),
    { separator: true },
    { label: t("Speed limit settings…"), icon: "options", onSelect: () => useUi.getState().openSheet({ kind: "settings", section: "speed" }) },
  ]);
}

type ProxyMode = "none" | "system" | "http" | "socks5";
const proxyLabel = (mode: ProxyMode) => ({ none: t("None"), system: t("System"), http: "HTTP(S)", socks5: "SOCKS5" })[mode];

/** The Proxy button's menu (#222): no proxy, the system's, or the one set in Settings › Proxy. */
function openProxyMenu(el: HTMLElement) {
  const p = useApp.getState().settings?.proxy;
  if (!p) return;
  const address = p.address.trim();
  const modes: ProxyMode[] = address ? ["none", "system", "http", "socks5"] : ["none", "system"];
  openMenuAt(el, [
    ...modes.map((m) => ({
      label: m === "http" || m === "socks5" ? `${proxyLabel(m)} · ${address}` : proxyLabel(m),
      checked: p.mode === m,
      onSelect: () => void patchSettings({ proxy: { mode: m } }),
    })),
    { separator: true },
    { label: t("Proxy settings…"), icon: "options", onSelect: () => useUi.getState().openSheet({ kind: "settings", section: "proxy" }) },
  ]);
}
