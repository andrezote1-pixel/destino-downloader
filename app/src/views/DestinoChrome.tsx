// Destino Downloader 1.1 — moldura da janela principal: barra de título com os menus, a barra
// com o botão Adicionar e a busca, e as abas de situação. Tudo chama as ações reais do programa.

import { useEffect, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { Checkbox } from "../components/Controls";
import { openMenuAt } from "../components/MenuHost";
import { LogoMark } from "../components/LogoMark";
import { Icon } from "../design/icons";
import { actions, patchSettings } from "../lib/actions";
import { api } from "../lib/api";
import { formatBytes } from "../lib/format";
import { t, tk } from "../lib/i18n";
import { keyLabel } from "../lib/platform";
import { canPause, canResume, categoryIcon, displayName, looksLikeUrl } from "../lib/present";
import { hexEncode } from "../lib/route";
import { counts, useApp, useCategoriesShown, type View } from "../lib/store";
import { openTools, selectedMediaPaths } from "../lib/tools";
import { attempt, toast, useUi } from "../lib/ui";
import type { MenuEntry } from "../lib/ui";
import { itemMenu } from "./itemMenu";
import { useVisibleIds } from "./useListing";
import { pickFile, readClipboardText, win } from "../lib/win";

export const APP_NAME = "Destino Downloader";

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
// Barra de título: ícone, nome, os menus e os botões da janela (Destino 1.1: numa linha só)

export function TitleBar({ title = APP_NAME, menus = false }: { title?: string; menus?: boolean }) {
  const [max, setMax] = useState(false);
  useEffect(() => {
    let off: (() => void) | undefined;
    void win.isMaximized().then(setMax);
    void win.onResized(() => void win.isMaximized().then(setMax)).then((u) => (off = u));
    return () => off?.();
  }, []);
  const brand = title === APP_NAME;
  return (
    <div className="dd-titlebar" data-tauri-drag-region onDoubleClick={() => void win.toggleMaximize()}>
      <span className="dd-titlebar__icon" data-tauri-drag-region>
        <LogoMark size={20} />
      </span>
      <span className="dd-titlebar__text" data-tauri-drag-region>
        {brand ? (
          <>
            Destino <span className="dd-titlebar__accent">Downloader</span>
          </>
        ) : (
          title
        )}
      </span>
      {menus && <MenuBar />}
      <span className="spacer" data-tauri-drag-region />
      <div className="dd-caps" onDoubleClick={(e) => e.stopPropagation()}>
        <button type="button" className="dd-cap" aria-label={t("Minimize")} data-tip={t("Minimize")} onClick={() => void win.minimize()}>
          <svg width="10" height="10" aria-hidden="true">
            <rect x="1" y="5" width="8" height="1.2" fill="currentColor" />
          </svg>
        </button>
        <button type="button" className="dd-cap" aria-label={max ? t("Restore") : t("Maximize")} data-tip={max ? t("Restore") : t("Maximize")} onClick={() => void win.toggleMaximize()}>
          {max ? (
            <svg width="10" height="10" aria-hidden="true">
              <rect x="1" y="3" width="6" height="6" fill="none" stroke="currentColor" strokeWidth="1.1" />
              <path d="M3 3V1h6v6H7" fill="none" stroke="currentColor" strokeWidth="1.1" />
            </svg>
          ) : (
            <svg width="10" height="10" aria-hidden="true">
              <rect x="1" y="1" width="8" height="8" fill="none" stroke="currentColor" strokeWidth="1.1" />
            </svg>
          )}
        </button>
        <button type="button" className="dd-cap dd-cap--close" aria-label={t("Close to tray")} data-tip={t("Close to tray")} onClick={() => void win.close()}>
          <svg width="10" height="10" aria-hidden="true">
            <path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------------------
// Menus (dentro da barra de título)

type MenuId = "file" | "downloads" | "actions" | "tools" | "help";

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
        { label: t("Phone (send links from the iPhone)…"), icon: "phone", onSelect: () => void attempt(api.openWindow("phone")) },
        { separator: true },
        { separator: true },
        { label: t("Compact rows"), checked: s?.appearance.density === "compact", onSelect: () => void patchSettings({ appearance: { density: s?.appearance.density === "compact" ? "comfortable" : "compact" } }) },
        {
          label: t("Interface size"),
          icon: "monitor",
          submenu: [100, 125, 150, 175, 200].map((v) => ({ label: `${v}%`, checked: (s?.appearance.uiScale ?? 100) === v, onSelect: () => void patchSettings({ appearance: { uiScale: v } }) })),
        },
        { separator: true },
        { label: t("Browser integration…"), icon: "browser", onSelect: () => ddActions.options("browser") },
        { label: t("Options…"), icon: "options", kbd: "Ctrl ,", onSelect: () => ddActions.options() },
      ];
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
  ["help", tk("Help")],
];

export function MenuBar() {
  const open = (id: MenuId, el: HTMLElement) => openMenuAt(el, menuEntries(id));
  return (
    <nav className="dd-menubar" aria-label={t("Menu")} onDoubleClick={(e) => e.stopPropagation()}>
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
    </nav>
  );
}

// ---------------------------------------------------------------------------------------
// Barra de ferramentas (Destino 1.1): um botão Adicionar, a busca e poucos atalhos

/** Tudo o que entra no programa, num lugar só. */
export function addMenu(): MenuEntry[] {
  const night = nightQueue();
  return [
    { label: t("Paste link"), icon: "link", kbd: "Ctrl V", onSelect: () => void pasteToAdd() },
    { label: t("Add link…"), icon: "add-url", kbd: "Ctrl N", onSelect: actions.openAddUrl },
    { label: t("Open .torrent file…"), icon: "magnet", onSelect: () => void ddActions.addTorrent() },
    { label: t("Several links at once…"), icon: "batch", onSelect: ddActions.captureLinks },
    { label: t("Video from a page…"), icon: "video", onSelect: () => void ddActions.downloadVideo() },
    ...(night ? ([{ separator: true }, { label: t("Night queue ({time})…", { time: night.schedule.startTime ?? "" }), icon: "moon", onSelect: ddActions.scheduler }] as MenuEntry[]) : []),
  ];
}

/** A fila com horário marcado (a "Madrugada"), se houver. */
function nightQueue() {
  return useApp.getState().queues.find((q) => q.schedule.enabled && q.schedule.startTime) ?? null;
}

/** Ctrl+V fora de um campo de texto, ou "Colar link": baixa o que estiver copiado. */
export async function pasteToAdd(): Promise<void> {
  const text = (await readClipboardText().catch(() => "")).trim();
  if (!text) {
    actions.openAddUrl();
    return;
  }
  const lines = text.split(/\s+/).filter((l) => looksLikeUrl(l));
  if (lines.length > 1) await attempt(api.batchFromText(lines.join("\n")), t("Could not add the links"));
  else if (lines.length === 1) await actions.addUrl(lines[0]);
  else {
    actions.openAddUrl();
    toast(t("No link copied"), { body: t("Copy a download link, a magnet link or a video page and try again.") });
  }
}

export function MainToolbar() {
  const anyActive = useApp((s) => Object.values(s.items).some((i) => !i.trashed && canPause(s.progress[i.id]?.status ?? i.status)));
  const anyStopped = useApp((s) => Object.values(s.items).some((i) => !i.trashed && canResume(s.progress[i.id]?.status ?? i.status)));
  const night = useApp(useShallow((s) => {
    const q = s.queues.find((x) => x.schedule.enabled && x.schedule.startTime);
    if (!q) return null;
    // Destino: only when something is waiting for that time (an empty queue said nothing useful).
    const waiting = Object.values(s.items).filter((i) => !i.trashed && i.queueId === q.id && i.status !== "completed").length;
    return waiting ? { name: displayName(q.name), time: q.schedule.startTime ?? "", running: q.running, waiting } : null;
  }));
  return (
    <header className="dd-bar" role="toolbar" aria-label={t("Download actions")}>
      <div className="dd-add">
        <button type="button" className="dd-add__main" data-tip={t("Paste a link or open the add window")} data-kbd="Ctrl V" onClick={() => void pasteToAdd()}>
          <Icon name="plus" size={18} strokeWidth={2.4} />
          {t("Add")}
        </button>
        <button type="button" className="dd-add__more" aria-label={t("More ways to add")} aria-haspopup="menu" onClick={(e) => openMenuAt(e.currentTarget.parentElement as HTMLElement, addMenu())}>
          <Icon name="chevron-down" size={15} strokeWidth={2.4} />
        </button>
      </div>
      <SearchField />
      <span className="spacer" />
      {night && (
        <button type="button" className="dd-chip" data-tip={t("They start by themselves at this time. Click to change the time.")} onClick={ddActions.scheduler}>
          <Icon name="moon" size={15} />
          {night.running ? t("{name} running", { name: night.name }) : t("{count} scheduled for {time}", { count: night.waiting, time: night.time })}
        </button>
      )}
      {anyActive ? (
        <button type="button" className="dd-ibtn" aria-label={t("Pause all")} data-tip={t("Pause all")} onClick={actions.pauseAll}>
          <Icon name="pause" size={18} />
        </button>
      ) : (
        <button type="button" className="dd-ibtn" aria-label={t("Resume all")} data-tip={t("Resume all")} disabled={!anyStopped} onClick={actions.resumeAll}>
          <Icon name="resume" size={18} />
        </button>
      )}
      <button type="button" className="dd-ibtn" aria-label={t("Open the downloads folder")} data-tip={t("Open the downloads folder")} onClick={ddActions.openFolder}>
        <Icon name="folder-open" size={18} />
      </button>
      <button type="button" className="dd-ibtn" aria-label={t("Options")} data-tip={t("Options")} data-kbd="Ctrl ," onClick={() => ddActions.options()}>
        <Icon name="settings" size={18} />
      </button>
    </header>
  );
}

// ---------------------------------------------------------------------------------------
// Abas de situação + filtro de tipo (no lugar da barra lateral)

type TabId = "all" | "downloading" | "waiting" | "finished" | "failed" | "trash";
const TABS: { id: TabId; label: string }[] = [
  { id: "all", label: tk("All") },
  { id: "downloading", label: tk("Downloading") },
  { id: "waiting", label: tk("In the queue") },
  { id: "finished", label: tk("Finished downloads") },
  { id: "failed", label: tk("With errors") },
  { id: "trash", label: tk("Trash") },
];

const viewOf = (id: TabId): View => (id === "all" ? { kind: "all" } : id === "trash" ? { kind: "trash" } : { kind: "status", id });
const tabOf = (v: View): TabId | null =>
  v.kind === "all" ? "all" : v.kind === "trash" ? "trash" : v.kind === "status" && (["downloading", "waiting", "finished", "failed"] as string[]).includes(v.id) ? (v.id as TabId) : null;

export function StatusTabs() {
  const view = useApp((s) => s.view);
  const selection = useApp((s) => s.selection);
  const visible = useVisibleIds();
  const n = useApp(useShallow((s) => {
    const c = counts(s);
    return { all: c.all, downloading: c.downloading, waiting: c.waiting, finished: c.finished, failed: c.failed, trash: c.trash };
  }));
  const catFilter = useApp((s) => s.catFilter);
  const cats = useApp((s) => s.categories);
  const showCats = useCategoriesShown();
  const cur = tabOf(view) ?? "all";
  const typeLabel = catFilter ? displayName(cats.find((c) => c.id === catFilter)?.name ?? catFilter) : t("All types");
  const typeMenu = (): MenuEntry[] => [
    { label: t("All types"), checked: !catFilter, onSelect: () => useApp.getState().setCatFilter(null) },
    { separator: true },
    ...cats.map((c) => ({ label: displayName(c.name), icon: categoryIcon(c), checked: catFilter === c.id, onSelect: () => useApp.getState().setCatFilter(c.id) })),
  ];
  if (selection.length) return <SelectionBar ids={selection} visible={visible} />;
  return (
    <div className="dd-tabs" role="tablist" aria-label={t("Show")}>
      <span className="dd-tabs__check">
        <Checkbox checked={false} label={t("Select all")} onChange={() => visible.length && useApp.getState().select(visible, visible[0])} />
      </span>
      {TABS.filter((x) => x.id === "all" || x.id === cur || n[x.id] > 0).map((x) => (
        <button
          key={x.id}
          type="button"
          role="tab"
          aria-selected={cur === x.id}
          className={`dd-tab${cur === x.id ? " on" : ""}${x.id === "failed" ? " dd-tab--err" : ""}`}
          onClick={() => useApp.getState().setView(viewOf(x.id))}
        >
          {t(x.label)}
          <b>{n[x.id]}</b>
        </button>
      ))}
      <span className="spacer" />
      {showCats && (
        <button type="button" className={`dd-typefilter${catFilter ? " on" : ""}`} aria-haspopup="menu" onClick={(e) => openMenuAt(e.currentTarget, typeMenu())}>
          <Icon name="filter" size={14} />
          {typeLabel}
          <Icon name="chevron-down" size={13} />
        </button>
      )}
    </div>
  );
}

/**
 * Destino: replaces the tabs while downloads are selected — what to do with all of them, in
 * plain buttons (the rest stays in "More").
 */
/** One window per different folder (at most 5, so a big selection doesn't flood the screen). */
function revealFolders(items: { id: string; saveDir: string }[]) {
  const seen = new Set<string>();
  for (const i of items) {
    if (seen.has(i.saveDir)) continue;
    seen.add(i.saveDir);
    actions.reveal(i.id);
    if (seen.size >= 5) break;
  }
}

function SelectionBar({ ids, visible }: { ids: string[]; visible: string[] }) {
  const items = useApp(useShallow((s) => ids.map((id) => s.items[id]).filter(Boolean)));
  const progress = useApp((s) => s.progress);
  const trash = useApp((s) => s.view.kind === "trash");
  const all = visible.length > 0 && visible.every((id) => ids.includes(id));
  const statusOf = (id: string, fallback: string) => progress[id]?.status ?? fallback;
  const resumable = items.filter((i) => canResume(statusOf(i.id, i.status) as never)).map((i) => i.id);
  const pausable = items.filter((i) => canPause(statusOf(i.id, i.status) as never)).map((i) => i.id);
  const one = items.length === 1 ? items[0] : null;
  const clear = () => useApp.getState().select([]);
  return (
    <div className="dd-tabs dd-selbar" role="toolbar" aria-label={t("Selected downloads")}>
      <span className="dd-tabs__check">
        <Checkbox
          checked={all}
          indeterminate={!all}
          label={all ? t("Select none") : t("Select all")}
          onChange={() => useApp.getState().select(all ? [] : visible, visible[0] ?? null)}
        />
      </span>
      <b className="dd-selbar__count">{t("{count} selected", { count: ids.length })}</b>
      {trash ? (
        <button type="button" className="dd-selbtn" onClick={() => void actions.restore(ids)}>
          <Icon name="restore" size={15} /> {t("Restore")}
        </button>
      ) : (
        <>
          {resumable.length > 0 && (
            <button type="button" className="dd-selbtn" onClick={() => actions.resume(resumable)}>
              <Icon name="play" size={15} /> {t("Start")}
            </button>
          )}
          {pausable.length > 0 && (
            <button type="button" className="dd-selbtn" onClick={() => actions.pause(pausable)}>
              <Icon name="pause" size={15} /> {t("Pause")}
            </button>
          )}
          {one && one.status === "completed" && (
            <button type="button" className="dd-selbtn" onClick={() => actions.open(one.id)}>
              <Icon name="open-file" size={15} /> {t("Open")}
            </button>
          )}
          {items.length > 0 && (
            <button type="button" className="dd-selbtn" onClick={() => revealFolders(items)}>
              <Icon name="folder-open" size={15} /> {t("Open folder")}
            </button>
          )}
          <button type="button" className="dd-selbtn" onClick={() => void actions.copyLinks(ids)}>
            <Icon name="link" size={15} /> {t("Copy links")}
          </button>
        </>
      )}
      <button type="button" className="dd-selbtn dd-selbtn--danger" onClick={() => actions.requestDelete(ids)}>
        <Icon name="trash" size={15} /> {trash ? t("Delete forever") : t("Delete")}
      </button>
      <button type="button" className="dd-selbtn" aria-haspopup="menu" onClick={(e) => openMenuAt(e.currentTarget, itemMenu(ids))}>
        {t("More")} <Icon name="chevron-down" size={13} />
      </button>
      <span className="spacer" />
      <button type="button" className="dd-selbtn" onClick={clear} title={t("Clear selection")}>
        <Icon name="close" size={15} /> {t("Clear selection")}
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------------------
// Busca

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
