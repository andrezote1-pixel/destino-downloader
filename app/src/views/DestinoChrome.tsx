// Destino Downloader — moldura da janela principal: barra de título de vidro e metal, menu
// clássico (Arquivo, Downloads, Ações, Ferramentas, Visualizar, Ajuda), faixa temática e a barra
// de ferramentas com ícones coloridos. Tudo chama as ações reais do programa.

import { useEffect, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { openMenuAt } from "../components/MenuHost";
import { GlossIcon, type GlossName } from "../components/GlossIcons";
import { LogoMark } from "../components/LogoMark";
import { Icon } from "../design/icons";
import { actions, patchSettings } from "../lib/actions";
import { api } from "../lib/api";
import { COLUMNS, toggleColumn, type ColumnKey } from "../lib/columns";
import { formatBytes } from "../lib/format";
import { t, tk } from "../lib/i18n";
import { keyLabel } from "../lib/platform";
import { canPause, canResume, displayName, looksLikeUrl } from "../lib/present";
import { hexEncode } from "../lib/route";
import { useApp } from "../lib/store";
import { openTools, selectedMediaPaths } from "../lib/tools";
import { attempt, toast, useUi } from "../lib/ui";
import type { MenuEntry } from "../lib/ui";
import { pickFile, readClipboardText, win } from "../lib/win";

export const APP_NAME = "Destino Downloader";
export const SLOGAN = "Seu destino. Suas regras. Seus downloads.";

// ---------------------------------------------------------------------------------------
// Ações compartilhadas pelo menu e pela barra de ferramentas

export const ddActions = {
  /** "Adicionar torrent": escolhe um arquivo .torrent e abre a janela de torrent. */
  addTorrent: async () => {
    const path = await pickFile([{ name: t("Torrent files"), extensions: ["torrent"] }]).catch(() => null);
    if (path) await attempt(api.openWindow("torrent", hexEncode(path)), t("Could not open the torrent"));
  },
  /** "Capturar links": a janela de vários links de uma vez. */
  captureLinks: () => useUi.getState().openDialog({ kind: "batch" }),
  /** "Baixar vídeo": usa o link copiado, se houver; senão abre "Adicionar link". */
  downloadVideo: async () => {
    const text = (await readClipboardText().catch(() => "")).trim();
    if (text && looksLikeUrl(text) && !text.startsWith("magnet:")) await actions.addUrl(text);
    else {
      actions.openAddUrl();
      toast(t("Paste the video's address"), { body: t("YouTube and other video sites open the video window with the qualities.") });
    }
  },
  openFolder: () => {
    const st = useApp.getState();
    const id = st.selection[st.selection.length - 1];
    if (id) actions.reveal(id);
    else {
      const dir = st.settings?.downloads.defaultDir;
      if (dir) void attempt(api.openPath(dir), t("Could not open the folder"));
    }
  },
  scheduler: () => {
    const st = useApp.getState();
    const queueId = st.view.kind === "queue" ? st.view.id : st.queues[0]?.id;
    useUi.getState().openSheet({ kind: "scheduler", queueId });
  },
  options: (section?: string) => useUi.getState().openSheet({ kind: "settings", section }),
};

// ---------------------------------------------------------------------------------------
// Barra de título

export function TitleBar({ title = APP_NAME }: { title?: string }) {
  const [max, setMax] = useState(false);
  useEffect(() => {
    let off: (() => void) | undefined;
    void win.isMaximized().then(setMax);
    void win.onResized(() => void win.isMaximized().then(setMax)).then((u) => (off = u));
    return () => off?.();
  }, []);
  return (
    <div className="dd-titlebar" data-tauri-drag-region onDoubleClick={() => void win.toggleMaximize()}>
      <span className="dd-titlebar__icon" data-tauri-drag-region>
        <LogoMark size={18} />
      </span>
      <span className="dd-titlebar__text" data-tauri-drag-region>
        {title}
      </span>
      <span className="spacer" data-tauri-drag-region />
      <div className="dd-caps" onDoubleClick={(e) => e.stopPropagation()}>
        <button type="button" className="dd-cap" aria-label={t("Minimize")} data-tip={t("Minimize")} onClick={() => void win.minimize()}>
          <svg width="10" height="10" aria-hidden="true">
            <rect x="1" y="6.5" width="8" height="2.2" fill="currentColor" />
          </svg>
        </button>
        <button type="button" className="dd-cap" aria-label={max ? t("Restore") : t("Maximize")} data-tip={max ? t("Restore") : t("Maximize")} onClick={() => void win.toggleMaximize()}>
          {max ? (
            <svg width="10" height="10" aria-hidden="true">
              <rect x="1" y="3" width="6" height="6" fill="none" stroke="currentColor" strokeWidth="1.5" />
              <path d="M3 3V1h6v6H7" fill="none" stroke="currentColor" strokeWidth="1.5" />
            </svg>
          ) : (
            <svg width="10" height="10" aria-hidden="true">
              <rect x="1" y="1" width="8" height="8" fill="none" stroke="currentColor" strokeWidth="1.6" />
            </svg>
          )}
        </button>
        <button type="button" className="dd-cap dd-cap--close" aria-label={t("Close to tray")} data-tip={t("Close to tray")} onClick={() => void win.close()}>
          <svg width="10" height="10" aria-hidden="true">
            <path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke="currentColor" strokeWidth="1.9" />
          </svg>
        </button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------------------
// Menu superior

type MenuId = "file" | "downloads" | "actions" | "tools" | "view" | "help";

function menuEntries(id: MenuId): MenuEntry[] {
  const st = useApp.getState();
  const ui = useUi.getState();
  const sel = st.selection;
  const items = sel.map((x) => st.items[x]).filter(Boolean);
  const one = items.length === 1 ? items[0] : undefined;
  const s = st.settings;
  const queue = st.queues.find((q) => q.id === (st.view.kind === "queue" ? st.view.id : "main")) ?? st.queues[0];
  switch (id) {
    case "file":
      return [
        { label: t("Add link…"), icon: "add-url", kbd: "Ctrl N", onSelect: actions.openAddUrl },
        { label: t("Add torrent…"), icon: "magnet", onSelect: () => void ddActions.addTorrent() },
        { label: t("Capture links…"), icon: "batch", onSelect: ddActions.captureLinks },
        { label: t("Download video…"), icon: "video", onSelect: () => void ddActions.downloadVideo() },
        { separator: true },
        { label: t("Mini window"), icon: "mini-mode", kbd: "Ctrl Shift M", onSelect: actions.toggleMini },
        { label: t("Open downloads folder"), icon: "folder-open", onSelect: () => s && void attempt(api.openPath(s.downloads.defaultDir), t("Could not open the folder")) },
        { separator: true },
        { label: t("Quit"), icon: "power", onSelect: () => void api.quit() },
      ];
    case "downloads":
      return [
        { label: t("Resume"), icon: "resume", disabled: !items.some((i) => canResume(i.status) || i.status === "queued"), onSelect: () => actions.resume(sel) },
        { label: t("Pause"), icon: "pause", disabled: !items.some((i) => canPause(i.status)), onSelect: () => actions.pause(sel) },
        { label: t("Start all"), icon: "start-all", onSelect: actions.resumeAll },
        { label: t("Stop all"), icon: "stop-all", onSelect: actions.pauseAll },
        { separator: true },
        { label: t("Open file"), icon: "open-file", disabled: !one || one.status !== "completed", onSelect: () => one && actions.open(one.id) },
        { label: t("Open folder"), icon: "folder-open", disabled: !one, onSelect: () => one && actions.reveal(one.id) },
        { label: t("Copy link"), icon: "link", disabled: !items.length, onSelect: () => void actions.copyLinks(sel) },
        { label: t("Refresh download address…"), icon: "refresh-url", disabled: !one || one.status === "completed", onSelect: () => one && ui.openDialog({ kind: "refreshUrl", id: one.id }) },
        { label: t("Properties"), icon: "properties", kbd: "F2", disabled: !one, onSelect: () => one && ui.openDialog({ kind: "properties", id: one.id }) },
        { separator: true },
        { label: t("Delete…"), icon: "delete", kbd: "Del", danger: true, disabled: !items.length, onSelect: () => actions.requestDelete(sel) },
        { label: t("Remove completed from the list"), icon: "delete-completed", onSelect: () => void attempt(api.removeCompleted(), t("Could not remove completed downloads")) },
      ];
    case "actions":
      return [
        queue?.running
          ? { label: t("Stop {name}", { name: displayName(queue.name) }), icon: "stop-queue", onSelect: () => void attempt(api.stopQueue(queue.id)) }
          : { label: queue ? t("Start {name}", { name: displayName(queue.name) }) : t("Start queue"), icon: "start-queue", disabled: !queue, onSelect: () => queue && void attempt(api.startQueue(queue.id)) },
        { label: t("Scheduler…"), icon: "scheduler", onSelect: ddActions.scheduler },
        {
          label: s?.downloads.speedLimiterEnabled ? t("Speed limiter on · {limit}", { limit: `${formatBytes(s.downloads.speedLimit)}/s` }) : t("Speed limiter"),
          icon: "speed-limiter",
          kbd: "Ctrl L",
          checked: !!s?.downloads.speedLimiterEnabled,
          onSelect: () => void actions.toggleLimiter(),
        },
        { separator: true },
        { label: t("Empty trash"), icon: "trash", danger: true, onSelect: () => ui.openDialog({ kind: "delete", ids: Object.values(st.items).filter((i) => i.trashed).map((i) => i.id), trash: false }) },
      ];
    case "tools":
      return [
        { label: t("Site grabber…"), icon: "grabber", onSelect: () => ui.openSheet({ kind: "grabber" }) },
        { label: t("Convert…"), icon: "convert", onSelect: () => openTools({ tab: "convert", paths: selectedMediaPaths() }) },
        { label: t("Make smaller…"), icon: "shrink", onSelect: () => openTools({ tab: "shrink", paths: selectedMediaPaths() }) },
        { label: t("AI models (Hugging Face)…"), icon: "model", onSelect: () => void attempt(api.openWindow("model")) },
        { separator: true },
        { label: t("Browser integration…"), icon: "browser", onSelect: () => ddActions.options("browser") },
        { label: t("Options…"), icon: "options", kbd: "Ctrl ,", onSelect: () => ddActions.options() },
      ];
    case "view": {
      const a = s?.appearance;
      const visible = a?.visibleColumns ?? [];
      return [
        { label: t("Sidebar"), checked: !ui.sidebarCollapsed, onSelect: () => ui.setSidebarCollapsed(!ui.sidebarCollapsed) },
        { label: t("Details pane"), checked: ui.bottomOpen, onSelect: () => ui.setBottom({ bottomOpen: !ui.bottomOpen }) },
        { label: t("Theme banner"), checked: a?.showBanner ?? true, onSelect: () => void patchSettings({ appearance: { showBanner: !(a?.showBanner ?? true) } }) },
        { label: t("Compact mode"), checked: !!a?.compactView, onSelect: () => void patchSettings({ appearance: { compactView: !a?.compactView } }) },
        { label: t("Compact rows"), checked: a?.density === "compact", onSelect: () => void patchSettings({ appearance: { density: a?.density === "compact" ? "comfortable" : "compact" } }) },
        {
          label: t("Columns"),
          icon: "columns",
          submenu: COLUMNS.filter((c) => c.key !== "name").map((c) => ({
            label: t(c.label),
            checked: visible.includes(c.key),
            onSelect: () => void patchSettings({ appearance: { visibleColumns: toggleColumn(visible, c.key as ColumnKey) } }),
          })),
        },
        {
          label: t("Interface size"),
          icon: "monitor",
          submenu: [100, 125, 150, 175, 200].map((v) => ({ label: `${v}%`, checked: (a?.uiScale ?? 100) === v, onSelect: () => void patchSettings({ appearance: { uiScale: v } }) })),
        },
        { separator: true },
        { label: t("Appearance…"), icon: "eye", onSelect: () => ddActions.options("appearance") },
      ];
    }
    case "help":
      return [
        { label: t("Keyboard shortcuts"), icon: "list", onSelect: () => ddActions.options("shortcuts") },
        { label: t("About Destino Downloader"), icon: "info", onSelect: () => ddActions.options("about") },
      ];
  }
}

const MENUS: [MenuId, string][] = [
  ["file", tk("File")],
  ["downloads", tk("Downloads")],
  ["actions", tk("Actions")],
  ["tools", tk("Tools")],
  ["view", tk("View")],
  ["help", tk("Help")],
];

export function MenuBar() {
  const open = (id: MenuId, el: HTMLElement) => openMenuAt(el, menuEntries(id));
  return (
    <nav className="dd-menubar" aria-label={t("Menu")} data-tauri-drag-region>
      {MENUS.map(([id, label]) => (
        <button
          key={id}
          type="button"
          className="dd-menubar__item"
          aria-haspopup="menu"
          onClick={(e) => open(id, e.currentTarget)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              open(id, e.currentTarget);
            }
          }}
        >
          {t(label)}
        </button>
      ))}
      <span className="spacer" data-tauri-drag-region />
    </nav>
  );
}

// ---------------------------------------------------------------------------------------
// Faixa temática (pode ser recolhida em Visualizar ou em Opções › Aparência)

export function ThemeBanner() {
  const show = useApp((s) => s.settings?.appearance.showBanner ?? true);
  const compact = useApp((s) => s.settings?.appearance.compactView ?? false);
  if (!show || compact) return null;
  return (
    <div className="dd-banner" data-tauri-drag-region>
      <span className="dd-banner__emblem" data-tauri-drag-region>
        <LogoMark size={58} />
      </span>
      <div className="dd-banner__name" data-tauri-drag-region>
        <span className="dd-banner__w1">Destino</span>
        <span className="dd-banner__w2">Downloader</span>
      </div>
      <span className="dd-banner__rule" aria-hidden="true" />
      <span className="dd-banner__slogan" data-tauri-drag-region>
        {SLOGAN}
      </span>
      <span className="spacer" data-tauri-drag-region />
      <button type="button" className="dd-banner__hide" aria-label={t("Hide the theme banner")} data-tip={t("Hide the theme banner")} onClick={() => void patchSettings({ appearance: { showBanner: false } })}>
        <Icon name="chevron-up" size={14} strokeWidth={2.2} />
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------------------
// Barra de ferramentas clássica

function ToolButton({ icon, label, tip, kbd, disabled, primary, pressed, onClick }: { icon: GlossName; label: string; tip?: string; kbd?: string; disabled?: boolean; primary?: boolean; pressed?: boolean; onClick: () => void }) {
  const size = useApp((s) => ({ small: 24, medium: 30, large: 38 })[s.settings?.appearance.iconSize ?? "medium"] ?? 30);
  return (
    <button
      type="button"
      className={`dd-tool${primary ? " dd-tool--primary" : ""}`}
      disabled={disabled}
      aria-pressed={pressed}
      data-tip={tip ?? label}
      data-kbd={kbd}
      onClick={onClick}
    >
      <GlossIcon name={icon} size={size} />
      <span className="dd-tool__label">{label}</span>
    </button>
  );
}

export function ClassicToolbar() {
  const selection = useApp((s) => s.selection);
  const sel = useApp(useShallow((s) => s.selection.map((id) => s.items[id]).filter(Boolean)));
  const hasStoppable = useApp((s) => Object.values(s.items).some((i) => canPause(i.status)));
  const anyResumable = sel.some((i) => canResume(i.status) || i.status === "queued");
  const anyPausable = sel.some((i) => canPause(i.status));
  return (
    <header className="dd-toolbar" role="toolbar" aria-label={t("Download actions")}>
      <div className="dd-toolbar__tools">
        <ToolButton icon="add-link" label={t("Add link")} tip={t("Add a download address")} kbd="Ctrl N" primary onClick={actions.openAddUrl} />
        <ToolButton icon="add-torrent" label={t("Add torrent")} tip={t("Open a .torrent file (magnet links: Add link)")} onClick={() => void ddActions.addTorrent()} />
        <ToolButton icon="capture" label={t("Capture links")} tip={t("Paste many links at once")} onClick={ddActions.captureLinks} />
        <ToolButton icon="video" label={t("Download video")} tip={t("Uses the copied video link")} onClick={() => void ddActions.downloadVideo()} />
        <span className="dd-sep" />
        <ToolButton icon="resume" label={t("Resume")} kbd="Space" disabled={!anyResumable} onClick={() => actions.resume(selection)} />
        <ToolButton icon="pause" label={t("Pause")} kbd="Space" disabled={!anyPausable} onClick={() => actions.pause(selection)} />
        <ToolButton icon="stop" label={t("Stop all")} disabled={!hasStoppable} onClick={actions.pauseAll} />
        <ToolButton icon="delete" label={t("Delete")} kbd="Del" disabled={!selection.length} onClick={() => actions.requestDelete(selection)} />
        <span className="dd-sep" />
        <ToolButton icon="open-folder" label={t("Open folder")} tip={selection.length ? t("Show the selected file in its folder") : t("Open the downloads folder")} onClick={ddActions.openFolder} />
        <ToolButton icon="scheduler" label={t("Scheduler")} onClick={ddActions.scheduler} />
        <ToolButton icon="options" label={t("Options")} kbd="Ctrl ," onClick={() => ddActions.options()} />
      </div>
      <span className="spacer" />
      <SearchField />
    </header>
  );
}

function SearchField() {
  const search = useApp((s) => s.search);
  const focusTick = useUi((s) => s.searchFocus);
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (focusTick) {
      ref.current?.focus();
      ref.current?.select();
    }
  }, [focusTick]);
  return (
    <label className="dd-search">
      <Icon name="search" size={15} />
      <input
        ref={ref}
        value={search}
        placeholder={t("Search downloads…")}
        aria-label={t("Search downloads")}
        onChange={(e) => useApp.getState().setSearch(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            useApp.getState().setSearch("");
            ref.current?.blur();
          }
          if (e.key === "ArrowDown") document.querySelector<HTMLElement>(".table__body")?.focus();
        }}
      />
      {search ? (
        <button type="button" className="search__clear" aria-label={t("Clear search")} onClick={() => useApp.getState().setSearch("")}>
          <Icon name="close" size={13} />
        </button>
      ) : (
        <span className="kbd">{keyLabel("Ctrl K")}</span>
      )}
    </label>
  );
}
