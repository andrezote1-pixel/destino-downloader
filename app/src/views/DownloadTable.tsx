import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { Checkbox } from "../components/Controls";
import { IconButton } from "../components/IconButton";
import { openMenuAt } from "../components/MenuHost";
import { FileTile, ProgressBar } from "../components/Visuals";
import { Icon } from "../design/icons";
import { actions } from "../lib/actions";
import { formatSpeed } from "../lib/format";
import { t } from "../lib/i18n";
import { canPause, canWatch, formatPct, isExpired, phraseOf, progressOf, statusView, torrentHealth } from "../lib/present";
import { shortcutKey } from "../lib/platform";
import { clickSelect, dragSelect, type MoveKey, moveSelect } from "../lib/selection";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { attempt, useUi } from "../lib/ui";
import { EmptyState } from "./EmptyState";
import { itemMenu } from "./itemMenu";
import { useVisibleIds } from "./useListing";
import { showInFolderLabel } from "../lib/platform";

// Destino 1.1: cada download é uma linha com nome, barra e uma frase.
const ROW = { comfortable: 76, compact: 62 } as const;

export function DownloadTable() {
  const ids = useVisibleIds();
  const density = useApp((s) => s.settings?.appearance.density ?? "comfortable");
  const selection = useApp((s) => s.selection);
  const scrollRef = useRef<HTMLDivElement>(null);
  const selected = useMemo(() => new Set(selection), [selection]);
  const rowH = ROW[density];

  const virt = useVirtualizer({
    count: ids.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowH,
    overscan: 10,
    getItemKey: (i) => ids[i],
  });
  useLayoutEffect(() => virt.measure(), [rowH, virt]);

  // Rows added after the first render play a short entrance animation (only those).
  const known = useRef<Set<string> | null>(null);
  const fresh = known.current ? new Set(ids.filter((id) => !known.current!.has(id))) : new Set<string>();
  useEffect(() => {
    known.current ??= new Set();
    ids.forEach((id) => known.current!.add(id));
  }, [ids]);


  const onKeyDown = (e: React.KeyboardEvent) => {
    const st = useApp.getState();
    const keys: Record<string, MoveKey> = { ArrowUp: "up", ArrowDown: "down", Home: "home", End: "end", PageUp: "pageUp", PageDown: "pageDown" };
    const move = keys[e.key];
    if (move) {
      e.preventDefault();
      const page = Math.max(1, Math.floor((scrollRef.current?.clientHeight ?? 400) / rowH) - 1);
      const next = moveSelect(ids, { selection: st.selection, anchor: st.anchor }, move, e.shiftKey, page);
      st.select(next.selection, next.anchor);
      const focus = next.selection[next.selection.length - 1];
      if (focus) virt.scrollToIndex(ids.indexOf(focus), { align: "auto" });
      return;
    }
    const focus = st.selection[st.selection.length - 1];
    if (e.key === "Enter" && focus) actions.activate(focus);
    else if (e.key === " " && st.selection.length) actions.toggle(st.selection);
    else if ((e.ctrlKey || e.metaKey) && shortcutKey(e) === "c" && st.selection.length) void actions.copyLinks(st.selection);
    else if (e.key === "ContextMenu" && st.selection.length) {
      const row = scrollRef.current?.querySelector<HTMLElement>(`[data-row-id="${CSS.escape(focus)}"]`);
      const r = row?.getBoundingClientRect();
      openMenuAt({ x: (r?.left ?? 200) + 120, y: r?.bottom ?? 200 }, itemMenu(st.selection));
    } else return;
    e.preventDefault();
  };

  // Holding the mouse button and moving across the rows selects them (#208): from the row
  // pressed (or the list's end, pressed below it) to the row under the pointer; with Ctrl it adds
  // to the selection. It starts only once the pointer reaches another row, so clicks stay clicks;
  // near the list's top or bottom edge the list scrolls along.
  const rowAt = (clientY: number) => {
    const inner = scrollRef.current?.querySelector<HTMLElement>(".table__inner");
    if (!inner) return -1;
    return Math.floor((clientY - inner.getBoundingClientRect().top) / rowH);
  };
  const startDragSelect = (e: React.MouseEvent, base: string[]) => {
    const body = scrollRef.current;
    if (e.button !== 0 || e.shiftKey || !body || !ids.length) return;
    const order = ids;
    const from = Math.max(0, Math.min(order.length - 1, rowAt(e.clientY)));
    let y = e.clientY;
    let dragging = false;
    let frame = 0;
    const update = () => {
      const to = rowAt(y);
      if (!dragging && Math.max(0, Math.min(order.length - 1, to)) === from) return;
      if (!dragging) {
        dragging = true;
        document.body.classList.add("is-drag-selecting");
      }
      const next = dragSelect(order, base, from, to);
      useApp.getState().select(next.selection, next.anchor);
    };
    const edgeScroll = () => {
      frame = 0;
      if (!dragging) return;
      const r = body.getBoundingClientRect();
      const head = body.querySelector<HTMLElement>(".thead")?.offsetHeight ?? 0;
      const top = r.top + head;
      const delta = y < top + 24 ? -Math.min(24, top + 24 - y) : y > r.bottom - 24 ? Math.min(24, y - (r.bottom - 24)) : 0;
      if (!delta) return;
      body.scrollTop += delta;
      update();
      frame = requestAnimationFrame(edgeScroll);
    };
    const move = (ev: MouseEvent) => {
      y = ev.clientY;
      update();
      if (dragging && !frame) frame = requestAnimationFrame(edgeScroll);
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      if (frame) cancelAnimationFrame(frame);
      document.body.classList.remove("is-drag-selecting");
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };

  const onRowMouseDown = (e: React.MouseEvent, id: string) => {
    if (e.button === 2 && selected.has(id)) return; // right-click keeps a multi-selection
    const st = useApp.getState();
    const ctrl = e.ctrlKey || e.metaKey;
    const before = st.selection;
    const next = clickSelect(ids, { selection: st.selection, anchor: st.anchor }, id, { ctrl, shift: e.shiftKey });
    st.select(next.selection, next.anchor);
    startDragSelect(e, ctrl ? before : []);
  };

  const onContextMenu = (e: React.MouseEvent, id: string) => {
    e.preventDefault();
    const st = useApp.getState();
    const target = st.selection.includes(id) ? st.selection : [id];
    if (!st.selection.includes(id)) st.select([id], id);
    openMenuAt({ x: e.clientX, y: e.clientY }, itemMenu(target));
  };

  return (
    <section className="table dd-list" style={{ ["--row-h" as string]: `${rowH}px` }}>
      <div
        ref={scrollRef}
        className="table__body"
        role="grid"
        aria-label={t("Downloads")}
        aria-rowcount={ids.length}
        aria-multiselectable="true"
        tabIndex={0}
        onKeyDown={onKeyDown}
        onMouseDown={(e) => {
          if (e.target !== e.currentTarget && !(e.target as HTMLElement).classList.contains("table__inner")) return;
          const ctrl = e.ctrlKey || e.metaKey;
          const before = useApp.getState().selection;
          if (!ctrl) useApp.getState().select([]);
          startDragSelect(e, ctrl ? before : []);
        }}
      >
        <div className="table__inner" style={{ height: virt.getTotalSize() }}>
          {virt.getVirtualItems().map((v) => {
            const id = ids[v.index];
            return (
              <Row
                key={id}
                id={id}
                index={v.index}
                top={v.start}
                selected={selected.has(id)}
                fresh={fresh.has(id)}
                compact={density === "compact"}
                onMouseDown={onRowMouseDown}
                onContextMenu={onContextMenu}
              />
            );
          })}
        </div>
        {!ids.length && <EmptyState />}
      </div>
    </section>
  );
}

/** Destino: the row's box adds or removes it from the selection (like Ctrl+click). */
function toggleSelected(id: string, on: boolean) {
  const st = useApp.getState();
  const rest = st.selection.filter((x) => x !== id);
  st.select(on ? [...rest, id] : rest, id);
}

interface RowProps {
  id: string;
  index: number;
  top: number;
  selected: boolean;
  fresh: boolean;
  compact: boolean;
  onMouseDown: (e: React.MouseEvent, id: string) => void;
  onContextMenu: (e: React.MouseEvent, id: string) => void;
}

// A finished file drags out of the list by its icon (#245), into a chat, an e-mail, a folder or
// a video editor; when its row is selected, every selected finished file goes along. The rest of
// the row still selects by dragging (#208). Not on Linux yet.
const CAN_DRAG_OUT = typeof navigator !== "undefined" && !/Linux/i.test(navigator.userAgent);

function dragOutProps(id: string) {
  const plain = (e: React.MouseEvent) => !(e.ctrlKey || e.metaKey || e.shiftKey);
  return {
    draggable: true,
    onDragStart: (e: React.DragEvent) => {
      e.preventDefault();
      const st = useApp.getState();
      const pick = st.selection.includes(id) ? st.selection : [id];
      const files = pick.filter((x) => st.items[x]?.status === "completed" && !st.missing[x]);
      void attempt(api.startFilesDrag(files.length ? files : [id]), t("Could not drag the file"));
    },
    // Pressing the icon keeps a selection it belongs to (to drag all of it) and doesn't start
    // selecting by dragging; with Ctrl or Shift it's a click on the row.
    onMouseDown: (e: React.MouseEvent) => {
      if (e.button !== 0 || !plain(e)) return;
      e.stopPropagation();
      const st = useApp.getState();
      if (!st.selection.includes(id)) st.select([id], id);
    },
    // Let go without dragging: just this row, as a click on the row would.
    onClick: (e: React.MouseEvent) => {
      const st = useApp.getState();
      if (plain(e) && (st.selection.length !== 1 || st.selection[0] !== id)) st.select([id], id);
    },
  };
}

const Row = memo(function Row({ id, index, top, selected, fresh, compact, onMouseDown, onContextMenu }: RowProps) {
  const item = useApp((s) => s.items[id]);
  const progress = useApp((s) => s.progress[id]);
  const queues = useApp((s) => s.queues);
  const gone = useApp((s) => !!s.missing[id]);
  if (!item) return null;
  const sv = statusView(item, progress);
  const p = progressOf(item, progress);
  const status = progress?.status ?? item.status;
  const live = status === "downloading";
  const done = status === "completed";
  const failed = status === "failed";
  const expired = isExpired(item);
  const missing = gone && done;
  const dragOut = CAN_DRAG_OUT && done && !gone;
  const torrent = item.kind === "torrent";
  const health = torrent && live ? torrentHealth(progress?.connections ?? 0) : null;
  const phrase = phraseOf(item, progress, queues);

  return (
    <div
      className={`row dd-row${selected ? " is-selected" : ""}${fresh ? " row--new" : ""}${failed ? " dd-row--err" : ""}${done ? " dd-row--done" : ""}`}
      role="row"
      aria-rowindex={index + 1}
      aria-selected={selected}
      data-row-id={id}
      style={{ transform: `translateY(${top}px)` }}
      onMouseDown={(e) => onMouseDown(e, id)}
      onDoubleClick={() => actions.activate(id)}
      onContextMenu={(e) => onContextMenu(e, id)}
    >
      <span className="dd-row__check" onMouseDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
        <Checkbox checked={selected} label={t("Select {name}", { name: item.fileName })} onChange={(on) => toggleSelected(id, on)} />
      </span>
      <span className={`dd-row__lead${failed ? " is-err" : ""}${dragOut ? " is-draggable" : ""}`} {...(dragOut ? dragOutProps(id) : {})}>
        {failed ? <Icon name="warning" size={compact ? 18 : 20} /> : <FileTile item={item} size={compact ? 20 : 24} thumbWidth={compact ? 32 : 40} />}
      </span>
      <div className="dd-row__main">
        <div className="dd-row__name" title={item.fileName}>
          {item.pinned && <Icon name="lock-closed" size={12} className="name__pin" title={t("Kept in list")} />}
          {item.fileName}
        </div>
        {!done && !failed && (
          <ProgressBar value={status === "processing" ? null : p.fraction} state={sv.bar} size="thin" label={t("{name} progress", { name: item.fileName })} />
        )}
        <div className={`dd-row__phrase${failed ? " is-err" : ""}`}>
          {done && <Icon name={missing ? "warning" : "status-completed"} size={13} className={missing ? "text-warning" : "text-success"} />}
          {missing && <span className="text-warning">{t("File missing")} · </span>}
          <span className="ellipsis">{phrase}</span>
          {health && <span className={`dd-health dd-health--${health.tone}`}>· {health.text}</span>}
        </div>
      </div>
      <div className="dd-row__speed tnum">
        {live && progress?.speed ? (
          <>
            {formatSpeed(progress.speed)}
            {!torrent && progress.connections > 0 && <small>{t("{count} connections", { count: progress.connections })}</small>}
          </>
        ) : null}
      </div>
      <div className="dd-row__cta" onMouseDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
        {done && !gone && item.extra?.extract?.state === "password" ? (
          <button type="button" className="dd-link" onClick={() => actions.unpack(id)}>
            {t("Enter password")}
          </button>
        ) : done && !gone ? (
          <button type="button" className="dd-link" onClick={() => actions.open(id)}>
            {t("Open")}
          </button>
        ) : expired ? (
          <button type="button" className="dd-link" onClick={() => useUi.getState().openDialog({ kind: "refreshUrl", id })}>
            {t("Renew link")}
          </button>
        ) : failed ? (
          <button type="button" className="dd-link" onClick={() => actions.resume([id])}>
            {t("Try again")}
          </button>
        ) : live || status === "connecting" ? (
          <span className="dd-row__pct tnum">{formatPct(p.pct)}</span>
        ) : null}
      </div>
      <div className="dd-row__acts" onMouseDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
        {!done && !failed && canWatch(item) && p.done > 0 && (
          <IconButton icon="play" label={t("Watch now")} size={17} onClick={() => void actions.watch(id)} />
        )}
        {!done && !failed && (canPause(status) ? (
          <IconButton icon="pause" label={t("Pause")} size={17} onClick={() => actions.pause([id])} />
        ) : (
          <IconButton icon="resume" label={t("Resume")} size={17} onClick={() => actions.resume([id])} />
        ))}
        {failed ? (
          <IconButton icon="close" label={t("Delete")} size={17} onClick={() => actions.requestDelete([id])} />
        ) : (
          <IconButton icon="folder-open" label={showInFolderLabel()} size={17} onClick={() => actions.reveal(id)} />
        )}
        <IconButton
          icon="more"
          label={t("More actions")}
          size={17}
          onClick={(e) => {
            const st = useApp.getState();
            const target = st.selection.includes(id) ? st.selection : [id];
            openMenuAt(e.currentTarget, itemMenu(target));
          }}
        />
      </div>
    </div>
  );
});
