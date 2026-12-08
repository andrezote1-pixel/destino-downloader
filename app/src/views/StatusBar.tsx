import { useEffect, useState } from "react";
import { Icon } from "../design/icons";
import { openMenuAt } from "../components/MenuHost";
import { patchSettings } from "../lib/actions";
import { api } from "../lib/api";
import { formatBytes, formatSpeed } from "../lib/format";
import { t, tr } from "../lib/i18n";
import { isActive, useApp } from "../lib/store";
import { useUi } from "../lib/ui";

/** Destino Downloader 1.1: rodapé enxuto — velocidade total, limite (quando ligado), espaço livre
 *  e se o navegador está conectado. O resto aparece ao passar o mouse. */
export function StatusBar() {
  const speed = useApp((s) => Object.values(s.progress).reduce((sum, p) => sum + (p.speed || 0), 0));
  const counts = useApp((s) => {
    let active = 0;
    let sharing = 0;
    for (const i of Object.values(s.items)) {
      if (i.trashed) continue;
      if (isActive(s.progress[i.id]?.status ?? i.status)) active++;
      if (i.kind === "torrent" && i.status === "completed" && i.extra?.seeding?.active) sharing++;
    }
    return `${active}|${sharing}`;
  });
  const [active, sharing] = counts.split("|").map(Number);
  const limiter = useApp((s) => s.settings?.downloads.speedLimiterEnabled ?? false);
  const limit = useApp((s) => s.settings?.downloads.speedLimit ?? 0);
  const dir = useApp((s) => s.settings?.downloads.defaultDir ?? "");
  const [free, setFree] = useState<number | null>(null);
  const [integration, setIntegration] = useState<"ok" | "closed" | "off" | null>(null);

  useEffect(() => {
    const loadIntegration = () =>
      void api.integrationStatus().then(
        (s) => setIntegration(s.extensionConnected && !s.extensionOutdated ? "ok" : s.extensionConnected ? "closed" : s.lastSeen ? "closed" : "off"),
        () => setIntegration(null),
      );
    loadIntegration();
    const timer = window.setInterval(loadIntegration, 30_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!dir) return;
    const load = () => void api.freeSpace(dir).then(setFree, () => setFree(null));
    load();
    const timer = window.setInterval(load, 60_000);
    return () => window.clearInterval(timer);
  }, [dir]);

  return (
    <footer className="statusbar dd-status">
      <span className="sb sb--speed" data-tip={active ? t("{count} downloading now", { count: active }) : t("Nothing downloading now")}>
        <Icon name="arrow-down" size={13} strokeWidth={2.4} />
        <b className="tnum">{speed ? formatSpeed(speed) : "0 B/s"}</b>
      </span>
      {sharing > 0 && (
        <span className="sb" data-tip={t("Finished torrents being shared")}>
          <Icon name="arrow-up" size={13} strokeWidth={2.4} />
          {t("{count} sharing", { count: sharing })}
        </span>
      )}
      <button type="button" className={`sb sb--btn${limiter ? " warn" : " sb--quiet"}`} onClick={(e) => openLimitMenu(e.currentTarget)} data-tip={t("Speed limit")} data-kbd="Ctrl L">
        <Icon name="speed-limiter" size={13} strokeWidth={2} />
        {limiter ? tr("Limit: {value}", { value: <b>{`${formatBytes(limit)}/s`}</b> }) : null}
      </button>
      <span className="spacer" />
      {free != null && (
        <span className="sb" data-tip={dir}>
          {t("{size} free", { size: formatBytes(free) })}
        </span>
      )}
      <button
        type="button"
        className={`sb sb--btn ${integration === "ok" ? "ok" : integration ? "warn" : ""}`}
        onClick={() => useUi.getState().openSheet({ kind: "settings", section: "browser" })}
        data-tip={t("Browser integration")}
      >
        <span className={`sb__dot${integration === "ok" ? " on" : ""}`} />
        {integration === "ok" ? t("Chrome connected") : integration === "closed" ? t("Browser needs attention") : integration === "off" ? t("Browser not connected") : "…"}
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
