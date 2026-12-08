import { useEffect, useMemo, useRef, useState } from "react";
import { Checkbox, TextField } from "../components/Controls";
import { RecentDirs } from "../components/RecentDirs";
import { openMenuAt } from "../components/MenuHost";
import { FileTile } from "../components/Visuals";
import { WindowFrame } from "../components/WindowFrame";
import { Icon } from "../design/icons";
import { api } from "../lib/api";
import { fileExtension, formatBytes, hostOf } from "../lib/format";
import { t, tk, tr } from "../lib/i18n";
import { categoryIcon, displayName } from "../lib/present";
import { useApp, useCategoriesShown } from "../lib/store";
import { groupPackages } from "../lib/packages";
import type { BatchInfo, LinkCheck, StartMode } from "../lib/types";
import { attempt } from "../lib/ui";
import { pickFolder, win } from "../lib/win";

/** The title the backend gives a batch of links from the clipboard; other titles (page titles) are shown as is. */
const CLIPBOARD_TITLE = tk("Links from clipboard");

/** Inline name editor: Enter or leaving the field keeps the name, Esc drops it. */
function RenameField({ initial, onDone }: { initial: string; onDone: (v?: string) => void }) {
  const [v, setV] = useState(initial);
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    // Focus with the name selected without its extension, as a file manager does.
    const el = ref.current;
    if (!el) return;
    el.focus();
    const ext = /(\.tar)?\.[^.]+$/i.exec(el.value);
    el.setSelectionRange(0, ext && ext.index > 0 ? ext.index : el.value.length);
  }, []);
  return (
    <input
      ref={ref}
      className="input batch__name"
      value={v}
      spellCheck={false}
      aria-label={t("File name")}
      onClick={(ev) => ev.stopPropagation()}
      onChange={(ev) => setV(ev.target.value)}
      onKeyDown={(ev) => {
        if (ev.key === "Enter") onDone(v);
        if (ev.key === "Escape") {
          ev.stopPropagation();
          onDone(undefined);
        }
      }}
      onBlur={() => onDone(v)}
    />
  );
}

export default function BatchWindow({ id }: { id: string }) {
  const [batch, setBatch] = useState<BatchInfo | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [cat, setCat] = useState("all");
  const [ext, setExt] = useState("");
  const [dir, setDir] = useState("");
  const [busy, setBusy] = useState(false);
  // Names typed for single links (#144), by address; `editing` is the row being renamed.
  const [names, setNames] = useState<Record<string, string>>({});
  const [editing, setEditing] = useState<string | null>(null);
  const categories = useApp((s) => s.categories);
  const showCats = useCategoriesShown();
  const queues = useApp((s) => s.queues);
  // Destino: packages (a folder each), the link check, and packages sent to a queue.
  const [grouped, setGrouped] = useState(false);
  const [pkgNames, setPkgNames] = useState<Record<string, string>>({});
  const [pkgQueue, setPkgQueue] = useState<Record<string, string>>({});
  const [checks, setChecks] = useState<Record<string, LinkCheck>>({});
  const [checking, setChecking] = useState(false);

  useEffect(() => {
    void api.getBatch(id).then((b) => {
      setBatch(b);
      if (b) setChecked(new Set(b.entries.map((e) => e.url)));
      // Packages start on when links really go together (the parts of an archive).
      if (b) setGrouped(groupPackages(b.entries, (e) => e.fileName || e.url.split("/").pop() || "").some((p) => p.entries.length > 1));
    });
  }, [id]);

  const entries = useMemo(() => batch?.entries ?? [], [batch]);
  const byCat = useMemo(() => {
    const m: Record<string, number> = {};
    for (const e of entries) m[e.category || "other"] = (m[e.category || "other"] ?? 0) + 1;
    return m;
  }, [entries]);
  const exts = ext
    .split(/[\s,;]+/)
    .map((x) => x.replace(/^\./, "").toLowerCase())
    .filter(Boolean);
  const shown = entries.filter((e) => (cat === "all" || (e.category || "other") === cat) && (!exts.length || exts.includes(fileExtension(e.fileName || e.url))));
  const sel = entries.filter((e) => checked.has(e.url));
  const allShown = shown.length > 0 && shown.every((e) => checked.has(e.url));
  const setAll = (on: boolean) => {
    const n = new Set(checked);
    shown.forEach((e) => (on ? n.add(e.url) : n.delete(e.url)));
    setChecked(n);
  };
  const sizeOf = (e: { url: string; size?: number | null }) => checks[e.url]?.size ?? e.size ?? null;
  const nameOf = (e: { url: string; fileName: string }) => names[e.url] || checks[e.url]?.fileName || e.fileName || e.url.split("/").pop() || "";
  const packages = useMemo(() => groupPackages(shown, nameOf), [shown, names, checks]); // eslint-disable-line react-hooks/exhaustive-deps
  const checkLinks = async () => {
    setChecking(true);
    const r = await attempt(api.checkLinks(id, shown.map((e) => e.url)), t("Could not check the links"));
    setChecking(false);
    if (!r) return;
    const next = { ...checks };
    for (const c of r) next[c.url] = c;
    setChecks(next);
    // Links that are gone leave the selection.
    const n = new Set(checked);
    r.filter((c) => !c.online).forEach((c) => n.delete(c.url));
    setChecked(n);
  };
  const confirm = async (mode: StartMode) => {
    setBusy(true);
    const packageOf: Record<string, string> = {};
    const packageQueues: Record<string, string> = {};
    if (grouped)
      for (const p of groupPackages(sel, nameOf)) {
        const name = (pkgNames[p.key] ?? p.name).trim() || p.name;
        p.entries.forEach((e) => (packageOf[e.url] = name));
        if (pkgQueue[p.key]) packageQueues[name] = pkgQueue[p.key];
      }
    const n = await attempt(
      api.confirmBatch({ id, urls: sel.map((e) => e.url), saveDir: dir || undefined, mode, names, packages: packageOf, packageQueues }),
      t("Could not add the downloads"),
    );
    setBusy(false);
    if (n !== undefined) void win.close();
  };
  const cancel = () => {
    void api.cancelBatch(id);
    void win.close();
  };

  return (
    <WindowFrame kind="batch" title={batch?.title === CLIPBOARD_TITLE ? t(CLIPBOARD_TITLE) : (batch?.title ?? t("Download links"))} icon={<Icon name="batch" size={17} className="text-accent" />} onClose={cancel} minimizable className="batch">
      <div className="batch__head">
        <div className="chips">
          <button type="button" className={`chip${cat === "all" ? " on" : ""}`} onClick={() => setCat("all")}>
            {t("All")} <em>{entries.length}</em>
          </button>
          {categories
            .filter((c) => byCat[c.id])
            .map((c) => (
              <button key={c.id} type="button" className={`chip${cat === c.id ? " on" : ""}`} onClick={() => setCat(c.id)}>
                <Icon name={categoryIcon(c)} size={13} strokeWidth={2} /> {displayName(c.name)} <em>{byCat[c.id]}</em>
              </button>
            ))}
        </div>
        <TextField value={ext} onChange={setExt} label={t("Filter by extension")} icon="filter" placeholder={t("Extensions: zip pdf")} />
      </div>
      {grouped ? (
        <div className="gtable batch__table batch__pkgs">
          <div className="gtable__rows">
            {packages.map((p) => {
              const on = p.entries.filter((e) => checked.has(e.url));
              const setPkg = (v: boolean) => {
                const n = new Set(checked);
                p.entries.forEach((e) => (v ? n.add(e.url) : n.delete(e.url)));
                setChecked(n);
              };
              return (
                <div key={p.key} className="dd-pkg">
                  <div className="dd-pkg__head">
                    <Checkbox checked={on.length === p.entries.length} indeterminate={on.length > 0 && on.length < p.entries.length} label={t("Select package {name}", { name: p.name })} onChange={setPkg} />
                    <Icon name="folder" size={15} />
                    <input type="text" value={pkgNames[p.key] ?? p.name} aria-label={t("Package name")} spellCheck={false} onChange={(ev) => setPkgNames({ ...pkgNames, [p.key]: ev.target.value })} />
                    <span className="dim tnum">
                      {t("{count} files", { count: p.entries.length })} · {formatBytes(p.entries.reduce((s, e) => s + (sizeOf(e) ?? 0), 0))}
                    </span>
                    <select value={pkgQueue[p.key] ?? ""} aria-label={t("Queue of the package")} onChange={(ev) => setPkgQueue({ ...pkgQueue, [p.key]: ev.target.value })}>
                      <option value="">{t("Like the others")}</option>
                      {queues.map((q) => (
                        <option key={q.id} value={q.id}>
                          {t("Queue: {name}", { name: displayName(q.name) })}
                        </option>
                      ))}
                    </select>
                  </div>
                  {p.entries.map((e) => {
                    const c = checks[e.url];
                    const toggle = () => {
                      const n = new Set(checked);
                      if (n.has(e.url)) n.delete(e.url);
                      else n.add(e.url);
                      setChecked(n);
                    };
                    return (
                      <div key={e.url} className={`dd-pkg__row${checked.has(e.url) ? "" : " is-off"}`} onClick={toggle}>
                        <Checkbox checked={checked.has(e.url)} label={t("Select {name}", { name: nameOf(e) })} onChange={toggle} />
                        <span className="nm ellipsis" title={e.url}>
                          <b>{nameOf(e)}</b> <small className="dim">{hostOf(e.url)}</small>
                        </span>
                        <span className="tnum">{formatBytes(sizeOf(e))}</span>
                        <span
                          className={`dd-dot${c ? (c.online ? " dd-dot--ok" : " dd-dot--bad") : ""}`}
                          title={c ? (c.online ? t("Online") : (c.error ?? t("Offline"))) : t("Not checked")}
                        />
                      </div>
                    );
                  })}
                </div>
              );
            })}
            {!shown.length && <p className="wempty">{batch ? t("No links match the filter.") : t("Loading…")}</p>}
          </div>
        </div>
      ) : (
      <div className={`gtable batch__table${showCats ? "" : " nocat"}`}>
        <div className="grow2 h">
          <Checkbox checked={allShown} indeterminate={!allShown && shown.some((e) => checked.has(e.url))} label={t("Select all shown")} onChange={(v) => setAll(v)} />
          <span />
          <span>{t("File")}</span>
          {showCats ? <span>{t("Category")}</span> : <span />}
          <span className="r">{t("Size")}</span>
        </div>
        <div className="gtable__rows">
          {shown.map((e) => {
            // The row and its checkbox both toggle (the checkbox stops its click from reaching the row).
            const toggle = () => {
              const n = new Set(checked);
              if (n.has(e.url)) n.delete(e.url);
              else n.add(e.url);
              setChecked(n);
            };
            return (
              <div key={e.url} className={`grow2${checked.has(e.url) ? "" : " is-off"}`} onClick={toggle}>
                <Checkbox checked={checked.has(e.url)} label={t("Select {name}", { name: e.fileName })} onChange={toggle} />
                <FileTile item={{ fileName: e.fileName || e.url, kind: "http", category: e.category, media: null }} size={26} />
                <span className="nm">
                  {editing === e.url ? (
                    <RenameField
                      initial={names[e.url] ?? e.fileName ?? ""}
                      onDone={(v) => {
                        if (v !== undefined) setNames({ ...names, [e.url]: v.trim() || (e.fileName ?? "") });
                        setEditing(null);
                      }}
                    />
                  ) : (
                    <b onDoubleClick={(ev) => { ev.stopPropagation(); setEditing(e.url); }}>{names[e.url] || e.fileName || e.url.split("/").pop()}</b>
                  )}
                  <small>{e.text ? `${e.text} · ` : ""}{hostOf(e.url)}</small>
                </span>
                {editing === e.url ? (
                  <span />
                ) : (
                  <button type="button" className="tb-btn batch__rename" aria-label={t("Rename {name}", { name: names[e.url] || e.fileName })} data-tip={t("Rename")} onClick={(ev) => { ev.stopPropagation(); setEditing(e.url); }}>
                    <Icon name="rename" size={14} />
                  </button>
                )}
                {showCats && <span className="dim">{displayName(categories.find((c) => c.id === e.category)?.name ?? "—")}</span>}
                <span className="r tnum">{formatBytes(e.size)}</span>
              </div>
            );
          })}
          {!shown.length && <p className="wempty">{batch ? t("No links match the filter.") : t("Loading…")}</p>}
        </div>
      </div>
      )}
      <div className="batch__save">
        <span className="field__label">{t("Save to")}</span>
        <div className="withbtn">
          <TextField value={dir} onChange={setDir} icon="folder" label={t("Save folder")} placeholder={t("Category folders (default)")} />
          <button type="button" className="btn" onClick={async () => setDir((await pickFolder(dir)) ?? dir)}>
            {t("Browse…")}
          </button>
          <RecentDirs current={dir} onPick={setDir} />
        </div>
      </div>
      <footer className="dialog__footer">
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => setAll(true)}>
          {t("Select all")}
        </button>
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => setAll(false)}>
          {t("Select none")}
        </button>
        <button type="button" className={`btn btn--ghost btn--sm${grouped ? " is-on" : ""}`} aria-pressed={grouped} onClick={() => setGrouped(!grouped)}>
          <Icon name="folder" size={14} /> {t("Packages")}
        </button>
        <button type="button" className="btn btn--ghost btn--sm" disabled={checking || !shown.length} onClick={() => void checkLinks()}>
          <Icon name="globe" size={14} /> {checking ? t("Checking…") : t("Check links")}
        </button>
        <span className="spacer" />
        <span className="sumtext">
          {tr("{selected} of {total} · {size}", { selected: <b>{sel.length}</b>, total: entries.length, size: <b>{formatBytes(sel.reduce((s, e) => s + (sizeOf(e) ?? 0), 0))}</b> })}
        </span>
        <div className="split">
          <button type="button" className="btn" disabled={!sel.length || busy} onClick={() => confirm({ type: "later" })}>
            {t("Later")}
          </button>
          <button
            type="button"
            className="btn"
            aria-label={t("Add to queue")}
            disabled={!sel.length || busy}
            onClick={(ev) => openMenuAt(ev.currentTarget, [{ heading: t("Add to queue") }, ...queues.map((q) => ({ label: displayName(q.name), icon: "queue" as const, onSelect: () => void confirm({ type: "queue", queueId: q.id }) }))])}
          >
            <Icon name="chevron-down" size={13} strokeWidth={2.2} />
          </button>
        </div>
        <button type="button" className="btn btn--primary" disabled={!sel.length || busy} onClick={() => confirm({ type: "now" })}>
          <Icon name="download" size={15} /> {t("Download {number}", { number: sel.length })}
        </button>
      </footer>
    </WindowFrame>
  );
}
