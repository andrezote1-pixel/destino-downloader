// Destino Downloader — registro de atividades por download (aba "Registro" do painel inferior).
// Alimentado pelos eventos reais do núcleo (adicionado, mudança de situação, concluído, falha);
// fica na memória enquanto o programa está aberto.

import { create } from "zustand";
import { onCoreEvent } from "./api";
import { t } from "./i18n";
import type { DownloadItem, Status } from "./types";

export interface ActivityEntry {
  at: number;
  kind: "info" | "ok" | "warn" | "error";
  text: string;
}

interface ActivityState {
  log: Record<string, ActivityEntry[]>;
  add: (id: string, entry: ActivityEntry) => void;
}

const MAX_PER_ITEM = 200;

export const useActivity = create<ActivityState>((set) => ({
  log: {},
  add: (id, entry) =>
    set((s) => {
      const list = [...(s.log[id] ?? []), entry];
      return { log: { ...s.log, [id]: list.slice(-MAX_PER_ITEM) } };
    }),
}));

function statusText(status: Status): { text: string; kind: ActivityEntry["kind"] } | null {
  switch (status) {
    case "queued":
      return { text: t("Waiting in the queue"), kind: "info" };
    case "connecting":
      return { text: t("Connecting to the server…"), kind: "info" };
    case "downloading":
      return { text: t("Download started"), kind: "info" };
    case "retrying":
      return { text: t("Connection lost; trying again"), kind: "warn" };
    case "processing":
      return { text: t("Processing the file"), kind: "info" };
    case "paused":
      return { text: t("Paused"), kind: "warn" };
    case "idle":
      return { text: t("Stopped"), kind: "warn" };
    default:
      return null;
  }
}

let started = false;

/** Começa a escutar os eventos do núcleo (uma vez, na janela principal). */
export function startActivityLog() {
  if (started) return;
  started = true;
  const last = new Map<string, Status>();
  const add = useActivity.getState().add;
  const note = (item: DownloadItem) => {
    const prev = last.get(item.id);
    last.set(item.id, item.status);
    if (prev === item.status) return;
    const s = statusText(item.status);
    if (s) add(item.id, { at: Date.now(), ...s });
  };
  void onCoreEvent((e) => {
    switch (e.type) {
      case "itemsAdded":
        for (const item of e.payload) {
          last.set(item.id, item.status);
          add(item.id, { at: Date.now(), kind: "info", text: t("Added to the list · {folder}", { folder: item.saveDir }) });
        }
        break;
      case "itemUpdated":
        note(e.payload);
        break;
      case "completed":
        last.set(e.payload.id, "completed");
        add(e.payload.id, { at: Date.now(), kind: "ok", text: t("Download complete") });
        break;
      case "failed":
        last.set(e.payload.id, "failed");
        add(e.payload.id, { at: Date.now(), kind: "error", text: e.payload.error || t("Download failed") });
        break;
    }
  });
}
