import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useState } from "react";

interface Item {
  id: string;
  name: string;
  status: string;
  active: boolean;
  paused: boolean;
  done: boolean;
  downloaded: number;
  size: number | null;
  speed: number;
  eta: number | null;
  file: boolean;
  torrent: boolean;
  error: string | null;
}

type Where = "phone" | "pc";

const PC_KEY = "destino.pcAddress";
const WHERE_KEY = "destino.where";

function stored(key: string): string {
  try {
    return localStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
}
function store(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* only a convenience */
  }
}

const size = (b: number | null) =>
  b == null ? "?" : b >= 1073741824 ? `${(b / 1073741824).toFixed(2).replace(".", ",")} GB` : b >= 1048576 ? `${(b / 1048576).toFixed(1).replace(".", ",")} MB` : `${Math.max(1, Math.round(b / 1024))} KB`;
const time = (s: number | null) => (s == null ? "" : s >= 3600 ? `${Math.floor(s / 3600)} h ${Math.round((s % 3600) / 60)} min` : s >= 60 ? `${Math.round(s / 60)} min` : `${s} s`);

export default function App() {
  const [items, setItems] = useState<Item[]>([]);
  const [link, setLink] = useState("");
  const [msg, setMsg] = useState<{ text: string; err?: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const [where, setWhere] = useState<Where>((stored(WHERE_KEY) as Where) || "phone");
  const [pc, setPc] = useState(stored(PC_KEY));
  const [settings, setSettings] = useState(false);
  const [menu, setMenu] = useState<Item | null>(null);

  const load = useCallback(async () => {
    try {
      const s = await invoke<{ items: Item[] }>("snapshot");
      setItems(s.items);
    } catch {
      /* next tick */
    }
  }, []);

  useEffect(() => {
    void load();
    const t = setInterval(() => {
      if (!document.hidden) void load();
    }, 1000);
    return () => clearInterval(t);
  }, [load]);

  const send = async () => {
    const url = link.trim();
    if (!url) return;
    setBusy(true);
    setMsg({ text: where === "pc" ? "Mandando para o PC…" : "Começando…" });
    try {
      if (where === "pc") {
        if (!pc) {
          setSettings(true);
          throw new Error("Cole primeiro o endereço do PC (botão ⚙︎).");
        }
        const r = await fetch(pc + encodeURIComponent(url));
        if (!r.ok) throw new Error(`O canal do PC respondeu ${r.status}`);
        setMsg({ text: "Enviado: o PC começa a baixar (se estiver desligado, começa quando ligar)." });
      } else {
        const m = await invoke<string>("add_link", { url });
        setMsg({ text: m });
        void load();
      }
      setLink("");
    } catch (e) {
      setMsg({ text: String(e instanceof Error ? e.message : e), err: true });
    } finally {
      setBusy(false);
    }
  };

  const paste = async () => {
    try {
      const t = await navigator.clipboard.readText();
      if (t) setLink(t.trim());
    } catch {
      setMsg({ text: "Toque e segure no campo para colar.", err: true });
    }
  };

  const openFiles = async () => {
    try {
      const dir = await invoke<string>("downloads_dir");
      await openUrl(`shareddocuments://${dir}`);
    } catch {
      setMsg({ text: "Abra o app Arquivos › No meu iPhone › Destino.", err: false });
    }
  };

  const pickWhere = (w: Where) => {
    setWhere(w);
    store(WHERE_KEY, w);
  };

  return (
    <div className="app">
      <header>
        <img src="/icon.png" alt="" />
        <h1>Destino</h1>
        <button type="button" className="icon" aria-label="Ajustes" onClick={() => setSettings(true)}>
          ⚙︎
        </button>
      </header>

      <div className="seg" role="tablist">
        <button type="button" className={where === "phone" ? "on" : ""} onClick={() => pickWhere("phone")}>
          No iPhone
        </button>
        <button type="button" className={where === "pc" ? "on" : ""} onClick={() => pickWhere("pc")}>
          No PC
        </button>
      </div>

      <form
        className="add"
        onSubmit={(e) => {
          e.preventDefault();
          void send();
        }}
      >
        <input value={link} onChange={(e) => setLink(e.target.value)} type="url" inputMode="url" placeholder="Cole o link, magnet ou do Drive/Mega…" autoCapitalize="off" autoCorrect="off" />
        <button type="button" className="ghost" onClick={() => void paste()}>
          Colar
        </button>
        <button type="submit" disabled={busy || !link.trim()}>
          Baixar
        </button>
      </form>
      <div className={`msg ${msg?.err ? "err" : ""}`}>{msg?.text ?? (where === "pc" ? "O link vai para o Destino do computador, de qualquer lugar." : "Arquivos, torrents e links do Drive, MediaFire, Mega…")}</div>

      {where === "phone" && (
        <>
          <div className="list">
            {items.length === 0 && <div className="empty">Nenhum download ainda.</div>}
            {items.map((i) => {
              const pct = i.size ? Math.min(100, (i.downloaded / i.size) * 100) : i.done ? 100 : 0;
              const sub = i.done
                ? `Concluído · ${size(i.size ?? i.downloaded)}`
                : i.active
                  ? `${i.status} · ${size(i.downloaded)} de ${size(i.size)}${i.speed ? ` · ${size(i.speed)}/s` : ""}${i.eta ? ` · faltam ${time(i.eta)}` : ""}`
                  : `${i.status}${i.size ? ` · ${Math.round(pct)}%` : ""}${i.error ? ` · ${i.error}` : ""}`;
              return (
                <div key={i.id} className={`it ${i.done ? "done" : ""}`}>
                  <div className="top">
                    <div className="name">
                      {i.torrent ? "🧲 " : ""}
                      {i.name || "…"}
                    </div>
                    {i.active ? (
                      <button type="button" className="btn" onClick={() => void invoke("pause", { id: i.id }).then(load)}>
                        Pausar
                      </button>
                    ) : !i.done && i.paused ? (
                      <button type="button" className="btn" onClick={() => void invoke("resume", { id: i.id }).then(load)}>
                        Continuar
                      </button>
                    ) : null}
                    <button type="button" className="btn more" aria-label="Mais" onClick={() => setMenu(i)}>
                      ⋯
                    </button>
                  </div>
                  <div className="bar">
                    <i style={{ width: `${pct}%` }} />
                  </div>
                  <div className="sub">{sub}</div>
                </div>
              );
            })}
          </div>
          <div className="foot">
            <p>Os arquivos ficam no app <b>Arquivos › No meu iPhone › Destino</b>.</p>
            <button type="button" className="ghost wide" onClick={() => void openFiles()}>
              Abrir no Arquivos
            </button>
            <p className="note">Pode sair do app e bloquear a tela: o Destino continua baixando e mostra o progresso na tela bloqueada. Só não feche o app arrastando para cima.</p>
          </div>
        </>
      )}

      {menu && (
        <div className="sheet" onClick={() => setMenu(null)}>
          <div className="card" onClick={(e) => e.stopPropagation()}>
            <div className="title">{menu.name}</div>
            <button
              type="button"
              className="ghost wide"
              onClick={() => {
                void invoke("remove", { id: menu.id, deleteFile: false }).then(load);
                setMenu(null);
              }}
            >
              Tirar da lista (manter o arquivo)
            </button>
            <button
              type="button"
              className="danger wide"
              onClick={() => {
                void invoke("remove", { id: menu.id, deleteFile: true }).then(load);
                setMenu(null);
              }}
            >
              Apagar o arquivo
            </button>
            <button type="button" className="ghost wide" onClick={() => setMenu(null)}>
              Cancelar
            </button>
          </div>
        </div>
      )}

      {settings && (
        <div className="sheet" onClick={() => setSettings(false)}>
          <div className="card" onClick={(e) => e.stopPropagation()}>
            <div className="title">Mandar para o PC</div>
            <p className="help">
              No computador: <b>Ferramentas › Celular › Botão “Compartilhar” › Copiar</b>. Cole aqui o endereço copiado (mande pelo WhatsApp para você mesmo, por exemplo).
            </p>
            <input
              value={pc}
              onChange={(e) => setPc(e.target.value.trim())}
              placeholder="https://ntfy.sh/destino-…/publish?message="
              autoCapitalize="off"
              autoCorrect="off"
            />
            <button
              type="button"
              className="wide"
              onClick={() => {
                const ok = /^https:\/\/ntfy\.sh\/destino-[0-9a-f]+\/publish\?message=$/.test(pc);
                if (pc && !ok) {
                  setMsg({ text: "Esse endereço não parece o do Destino do PC.", err: true });
                  return;
                }
                store(PC_KEY, pc);
                setSettings(false);
                setMsg({ text: pc ? "Pronto: o “No PC” manda os links para o computador." : "Endereço do PC apagado." });
              }}
            >
              Salvar
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
