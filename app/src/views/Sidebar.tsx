import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { categoryGloss, GlossIcon, type GlossName } from "../components/GlossIcons";
import { openMenuAt } from "../components/MenuHost";
import { Icon, type IconName } from "../design/icons";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { displayName } from "../lib/present";
import { type AppState, counts, useApp, type View } from "../lib/store";
import { openTools, selectedMediaPaths } from "../lib/tools";
import { attempt, useUi } from "../lib/ui";
import { openFolderLabel } from "../lib/platform";

const same = (a: View, b: View) => a.kind === b.kind && ("id" in a ? a.id : "") === ("id" in b ? b.id : "");

function NavItem({ view, icon, gloss, label, extra, onContext }: { view: View; icon?: IconName; gloss?: GlossName; label: string; extra?: ReactNode; onContext?: (e: React.MouseEvent) => void }) {
  const current = useApp((s) => same(s.view, view));
  const rail = useUi((s) => s.sidebarCollapsed);
  return (
    <button
      type="button"
      className="side-item"
      aria-current={current ? "true" : undefined}
      aria-label={rail ? label : undefined}
      data-tip={rail ? label : undefined}
      onClick={() => useApp.getState().setView(view)}
      onContextMenu={
        onContext &&
        ((e) => {
          e.preventDefault();
          onContext(e);
        })
      }
    >
      {gloss ? <GlossIcon name={gloss} size={18} /> : icon ? <Icon name={icon} size={16} /> : null}
      <span className="side-item__label">{label}</span>
      {extra}
    </button>
  );
}

const Count = ({ n }: { n: number }) => <span className="count">{n}</span>;

/** A Tools entry: opens the Tools window (with the selected finished media files, if any). */
function ToolItem({ icon, label, tab }: { icon: IconName; label: string; tab: "convert" | "shrink" }) {
  const rail = useUi((s) => s.sidebarCollapsed);
  return (
    <button type="button" className="side-item" aria-label={rail ? label : undefined} data-tip={rail ? label : undefined} onClick={() => openTools({ tab, paths: selectedMediaPaths() })}>
      <Icon name={icon} size={16} />
      <span className="side-item__label">{label}</span>
    </button>
  );
}

export function Sidebar() {
  const items = useApp((s) => s.items);
  const c = useMemo(() => counts({ items } as AppState), [items]);
  const categories = useApp((s) => s.categories);
  const showCategories = useApp((s) => s.settings?.appearance.showCategories ?? true);
  // A category hidden from the sidebar can't stay the view nobody can leave by its own entry.
  useEffect(() => {
    if (!showCategories && useApp.getState().view.kind === "category") useApp.getState().setView({ kind: "all" });
  }, [showCategories]);
  const queues = useApp((s) => s.queues);
  const projects = useApp((s) => s.grabberProjects);
  const ui = useUi.getState;
  // #239: the sidebar as a narrow icon rail, kept per viewer between launches.
  const rail = useUi((s) => s.sidebarCollapsed);
  // The list scrolls without a scrollbar: a soft fade at an edge says there's more there (with
  // the Tools section, Grabber and Trash can be below the edge in a small window).
  const navRef = useRef<HTMLElement>(null);
  const [moreBelow, setMoreBelow] = useState(false);
  const [moreAbove, setMoreAbove] = useState(false);
  useEffect(() => {
    const nav = navRef.current;
    if (!nav) return;
    const check = () => {
      setMoreAbove(nav.scrollTop > 2);
      setMoreBelow(nav.scrollTop + nav.clientHeight < nav.scrollHeight - 2);
    };
    check();
    nav.addEventListener("scroll", check, { passive: true });
    const ro = new ResizeObserver(check);
    ro.observe(nav);
    for (const child of Array.from(nav.children)) ro.observe(child);
    return () => {
      nav.removeEventListener("scroll", check);
      ro.disconnect();
    };
  }, [categories.length, queues.length, projects.length]);

  const categoryMenu = (id: string) => (e: React.MouseEvent) => {
    const cat = useApp.getState().categories.find((x) => x.id === id);
    if (!cat) return;
    openMenuAt({ x: e.clientX, y: e.clientY }, [
      { label: t("Edit category…"), icon: "rename", onSelect: () => ui().openDialog({ kind: "category", category: cat }) },
      { label: openFolderLabel(), icon: "folder-open", disabled: !cat.saveDir, onSelect: () => cat.saveDir && void attempt(api.openPath(cat.saveDir)) },
      { separator: true },
      { label: t("Delete category"), icon: "delete", danger: true, disabled: cat.builtin, onSelect: () => void attempt(api.deleteCategory(cat.id), t("Could not delete the category")) },
    ]);
  };
  const queueMenu = (id: string) => (e: React.MouseEvent) => {
    const q = useApp.getState().queues.find((x) => x.id === id);
    if (!q) return;
    openMenuAt({ x: e.clientX, y: e.clientY }, [
      q.running
        ? { label: t("Stop queue"), icon: "stop-queue", onSelect: () => void attempt(api.stopQueue(q.id)) }
        : { label: t("Start queue"), icon: "start-queue", onSelect: () => void attempt(api.startQueue(q.id)) },
      { label: t("Edit schedule…"), icon: "scheduler", onSelect: () => ui().openSheet({ kind: "scheduler", queueId: q.id }) },
      { separator: true },
      { label: t("Delete queue"), icon: "delete", danger: true, disabled: q.builtin, onSelect: () => void attempt(api.deleteQueue(q.id), t("Could not delete the queue")) },
    ]);
  };

  const progress = useApp((s) => s.progress);
  const c2 = useMemo(() => counts({ items, progress, queues } as AppState), [items, progress, queues]);
  return (
    <aside className="sidebar dd-side" aria-label={t("Library")} data-collapsed={rail || undefined}>
      <nav className="nav" ref={navRef} data-more-below={moreBelow || undefined} data-more-above={moreAbove || undefined}>
        <Group id="downloads" title={t("Downloads")}>
          <NavItem view={{ kind: "all" }} gloss="all" label={t("All downloads")} extra={<Count n={c.all} />} />
          <NavItem view={{ kind: "status", id: "downloading" }} gloss="downloading" label={t("Downloading")} extra={<Count n={c2.downloading} />} />
          <NavItem view={{ kind: "status", id: "finished" }} gloss="completed" label={t("Completed downloads")} extra={<Count n={c.finished} />} />
          <NavItem view={{ kind: "status", id: "paused" }} gloss="paused" label={t("Paused downloads")} extra={<Count n={c2.paused} />} />
          <NavItem view={{ kind: "status", id: "queued" }} gloss="queued" label={t("In the queue")} extra={<Count n={c2.queued} />} />
          <NavItem view={{ kind: "status", id: "scheduled" }} gloss="scheduled" label={t("Scheduled downloads")} extra={<Count n={c2.scheduled} />} />
          <NavItem view={{ kind: "status", id: "failed" }} gloss="failed" label={t("With errors")} extra={<Count n={c.failed} />} />
        </Group>

        {showCategories && (
          <Group id="categories" title={t("Categories")} onAdd={() => ui().openDialog({ kind: "category" })} addLabel={t("New category")}>
            {categories.map((cat) => (
              <NavItem
                key={cat.id}
                view={{ kind: "category", id: cat.id }}
                gloss={categoryGloss(cat.id)}
                label={displayName(cat.name)}
                extra={<Count n={c.byCategory[cat.id] ?? 0} />}
                onContext={categoryMenu(cat.id)}
              />
            ))}
          </Group>
        )}

        <Group id="queues" title={t("Queues")} onAdd={() => ui().openSheet({ kind: "scheduler", queueId: "new" })} addLabel={t("New queue")}>
          {queues.map((q) => (
            <NavItem
              key={q.id}
              view={{ kind: "queue", id: q.id }}
              gloss={q.id === "night" ? "night" : q.schedule.enabled && !q.running ? "scheduled" : "queue"}
              label={displayName(q.name)}
              onContext={queueMenu(q.id)}
              extra={
                q.running ? (
                  <span className="q-live" data-tip={t("Running")}>
                    <span className="status-dot status-dot--live" />
                    {c.byQueue[q.id] ?? 0}
                  </span>
                ) : q.schedule.enabled && q.schedule.startTime ? (
                  <span className="q-time" data-tip={t("Next scheduled start")}>
                    {q.schedule.startTime}
                  </span>
                ) : (
                  <Count n={c.byQueue[q.id] ?? 0} />
                )
              }
            />
          ))}
        </Group>

        <Group id="tools" title={t("Tools")} startClosed>
          <ToolItem icon="convert" label={t("Convert")} tab="convert" />
          <ToolItem icon="shrink" label={t("Make smaller")} tab="shrink" />
          <button type="button" className="side-item" title={t("Download a model from Hugging Face")} aria-label={rail ? t("AI models") : undefined} data-tip={rail ? t("AI models") : undefined} onClick={() => void attempt(api.openWindow("model"))}>
            <Icon name="model" size={16} />
            <span className="side-item__label">{t("AI models")}</span>
          </button>
        </Group>

        <Group id="grabber" title={t("Site grabber")} onAdd={() => ui().openSheet({ kind: "grabber", projectId: null })} addLabel={t("New grabber project")} startClosed>
          {projects.map((p) => (
            <NavItem
              key={p.id}
              view={{ kind: "grabber", id: p.id }}
              gloss="grabber"
              label={p.name}
              extra={<Count n={p.results.files?.length ?? 0} />}
              onContext={(e) =>
                openMenuAt({ x: e.clientX, y: e.clientY }, [
                  { label: t("Open project…"), icon: "grabber", onSelect: () => ui().openSheet({ kind: "grabber", projectId: p.id }) },
                  { separator: true },
                  { label: t("Delete project"), icon: "delete", danger: true, onSelect: () => void attempt(api.deleteGrabberProject(p.id).then(() => api.grabberProjects()).then((g) => useApp.setState({ grabberProjects: g }))) },
                ])
              }
            />
          ))}
        </Group>
        <NavItem
          view={{ kind: "trash" }}
          gloss="trash"
          label={t("Trash")}
          extra={<Count n={c.trash} />}
          onContext={(e) => openMenuAt({ x: e.clientX, y: e.clientY }, [{ label: t("Empty trash"), icon: "delete", danger: true, disabled: !c.trash, onSelect: () => void attempt(api.emptyTrash(), t("Could not empty the trash")) }])}
        />
      </nav>
    </aside>
  );
}

const GROUP_KEY = "destino.sidebar.closed";
function readClosed(): Record<string, boolean> {
  try {
    return JSON.parse(localStorage.getItem(GROUP_KEY) ?? "{}") as Record<string, boolean>;
  } catch {
    return {};
  }
}

/** Grupo recolhível da barra lateral (o estado fica guardado neste computador). */
function Group({ id, title, children, onAdd, addLabel, startClosed }: { id: string; title: string; children: ReactNode; onAdd?: () => void; addLabel?: string; startClosed?: boolean }) {
  const [closed, setClosed] = useState<boolean>(() => readClosed()[id] ?? !!startClosed);
  const toggle = () => {
    const next = !closed;
    setClosed(next);
    try {
      localStorage.setItem(GROUP_KEY, JSON.stringify({ ...readClosed(), [id]: next }));
    } catch {
      /* armazenamento indisponível: só não lembra */
    }
  };
  return (
    <div className={`dd-group${closed ? " is-closed" : ""}`}>
      <div className="dd-group__head">
        <button type="button" className="dd-group__toggle" aria-expanded={!closed} onClick={toggle}>
          <Icon name={closed ? "chevron-right" : "chevron-down"} size={12} strokeWidth={2.4} />
          <span>{title}</span>
        </button>
        {onAdd && (
          <button type="button" className="side-section__add" aria-label={addLabel} data-tip={addLabel} onClick={onAdd}>
            <Icon name="plus" size={14} />
          </button>
        )}
      </div>
      {!closed && <div className="dd-group__body">{children}</div>}
    </div>
  );
}

