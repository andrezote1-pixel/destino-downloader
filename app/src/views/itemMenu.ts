// Context menu for one or more downloads (right-click, "…" button).

import { actions } from "../lib/actions";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { GIF_MAX_SECONDS, PRESETS, presetLabel, quickTargets, TARGET_NAMES } from "../lib/media";
import { convertOptions, isIpadReady } from "../lib/convert";
import { canFindSubtitle, canUseAi, canPause, canResume, canWatch, displayName } from "../lib/present";
import type { PostAction } from "../lib/types";
import { useApp } from "../lib/store";
import { mediaPath, openTools, quickConvert } from "../lib/tools";
import { attempt, type MenuEntry, useUi } from "../lib/ui";
import { propertiesLabel, showInFolderLabel } from "../lib/platform";

export function itemMenu(ids: string[]): MenuEntry[] {
  const st = useApp.getState();
  const list = ids.map((id) => st.items[id]).filter(Boolean);
  if (!list.length) return [];
  const one = list.length === 1 ? list[0] : null;
  const ui = useUi.getState();
  const trash = list.every((i) => i.trashed);

  if (trash) {
    return [
      { label: t("Restore"), icon: "retry", onSelect: () => actions.restore(ids) },
      { separator: true },
      { label: t("Delete permanently…"), icon: "delete", danger: true, kbd: "Del", onSelect: () => ui.openDialog({ kind: "delete", ids, trash: true }) },
    ];
  }

  const done = one?.status === "completed";
  const inQueue = list.some((i) => i.queueId);
  const queueEntries: MenuEntry[] = [
    ...st.queues.map((q) => ({
      label: displayName(q.name),
      checked: list.every((i) => i.queueId === q.id),
      onSelect: () => actions.moveToQueue(ids, q.id),
    })),
    { separator: true },
    { label: t("Remove from queue"), disabled: !inQueue, onSelect: () => actions.moveToQueue(ids, null) },
  ];
  const categoryEntries: MenuEntry[] = st.categories.map((c) => ({
    label: displayName(c.name),
    checked: list.every((i) => i.category === c.id),
    onSelect: () => actions.moveToCategory(ids, c.id),
  }));

  // A finished picture, song or video: convert it, or make it smaller for a size limit.
  const media = mediaPath(one);
  const tools: MenuEntry[] =
    media && one
      ? [
          { separator: true },
          {
            label: t("Convert to"),
            icon: "convert",
            submenu: [
              ...quickTargets(one.fileName)
                // A GIF only for short clips (when the length is known).
                .filter((x) => x !== "gif" || (one.media?.duration ?? 0) <= GIF_MAX_SECONDS)
                .map((x) => ({ label: TARGET_NAMES[x], onSelect: () => void quickConvert(one, x) })),
              { separator: true },
              { label: t("More…"), onSelect: () => openTools({ tab: "convert", paths: [media] }) },
            ],
          },
          {
            label: t("Make smaller"),
            icon: "shrink",
            submenu: [
              ...PRESETS.map((p) => ({ label: presetLabel(p.id), onSelect: () => openTools({ tab: "shrink", paths: [media], preset: p.id }) })),
              { separator: true },
              { label: t("Custom size…"), onSelect: () => openTools({ tab: "shrink", paths: [media], preset: "custom" }) },
            ],
          },
        ]
      : [];

  // Destino: what happens once these downloads finish.
  const running = list.filter((i) => i.status !== "completed");
  const finish = (a: PostAction | null) => () =>
    void attempt(api.setFinishAction(running.map((i) => i.id), a), t("Could not change the download"));
  const current = running.length ? (running[0].extra?.onComplete?.type ?? "none") : "none";
  const same = running.every((i) => (i.extra?.onComplete?.type ?? "none") === current);
  const finishEntries: MenuEntry[] = [
    { label: t("Nothing"), checked: same && current === "none", onSelect: finish(null) },
    { separator: true },
    { label: t("Shut down the computer"), checked: same && current === "shutdown", onSelect: finish({ type: "shutdown" }) },
    { label: t("Sleep"), checked: same && current === "sleep", onSelect: finish({ type: "sleep" }) },
    { label: t("Hibernate"), checked: same && current === "hibernate", onSelect: finish({ type: "hibernate" }) },
    { label: t("Lock the computer"), checked: same && current === "lock", onSelect: finish({ type: "lock" }) },
    { label: t("Close Destino"), checked: same && current === "exit", onSelect: finish({ type: "exit" }) },
    { label: t("Play a sound"), checked: same && current === "sound", onSelect: finish({ type: "sound" }) },
  ];
  const inOrder = running.length > 0 && running.every((i) => i.extra?.sequential);
  const archive = one && /\.(zip|7z|rar|001)$/i.test(one.fileName) ? one : null;
  const seeding = one?.extra?.seeding?.active ? one : null;
  // Destino: "Convert to…" (only the converted file stays) and the iPad's Books app.
  const doneOne = one && one.status === "completed" && one.kind !== "torrent" ? one : null;
  const converting = doneOne?.extra?.convert?.state === "running";
  const convertTo = doneOne ? convertOptions(doneOne.fileName).filter((o) => o.value) : [];
  const convertEntries: MenuEntry[] =
    doneOne && convertTo.length
      ? [
          {
            label: t("Convert to"),
            icon: "convert" as const,
            disabled: converting,
            submenu: convertTo.map((o) => ({
              label: o.label,
              onSelect: () =>
                void attempt(
                  o.value === "ipad" && isIpadReady(doneOne.fileName) ? api.openShare(doneOne.id) : api.convertItem(doneOne.id, o.value === "ipad" ? "epub" : o.value, o.value === "ipad"),
                  t("Could not convert"),
                ),
            })),
          },
        ]
      : [];
  const ipadEntry: MenuEntry[] =
    doneOne && isIpadReady(doneOne.fileName)
      ? [{ label: t("Send to the iPad (Books app)"), icon: "upload" as const, onSelect: () => void attempt(api.openShare(doneOne.id), t("Could not open the window")) }]
      : [];
  const aiEntries: MenuEntry[] =
    doneOne && canUseAi(doneOne)
      ? [
          { label: t("Make a subtitle with AI"), icon: "subtitle" as const, onSelect: () => void attempt(api.aiTranscribe(doneOne.id, false), t("Could not start the AI")) },
          { label: t("Transcribe to text (AI)"), icon: "subtitle" as const, onSelect: () => void attempt(api.aiTranscribe(doneOne.id, true), t("Could not start the AI")) },
        ]
      : [];
  const destino: MenuEntry[] = [
    ...convertEntries,
    ...ipadEntry,
    ...aiEntries,
    ...(one && canWatch(one) ? [{ label: t("Watch now"), icon: "play" as const, onSelect: () => void actions.watch(one.id) }] : []),
    ...(one && canFindSubtitle(one)
      ? [
          {
            label: one.extra?.music ? t("Find the lyrics") : t("Find a Portuguese subtitle"),
            icon: "subtitle" as const,
            onSelect: () => void attempt(api.findSubtitle(one.id), t("Could not look for the subtitle")),
          },
        ]
      : []),
    ...(archive ? [{ label: t("Unpack now"), icon: "file-archive" as const, disabled: !done, onSelect: () => actions.unpack(archive.id) }] : []),
    ...(seeding ? [{ label: t("Stop sharing"), icon: "upload" as const, onSelect: () => void attempt(api.stopSeeding(seeding.id), t("Could not change the download")) }] : []),
    ...(running.length
      ? [
          { label: t("Download in order"), icon: "list" as const, checked: inOrder, onSelect: () => void attempt(api.setSequential(running.map((i) => i.id), !inOrder), t("Could not change the download")) },
          { label: t("When this download finishes"), icon: "power" as const, submenu: finishEntries },
        ]
      : []),
  ];

  return [
    { label: t("Open"), icon: "open-file", kbd: "Enter", disabled: !done, onSelect: () => one && actions.open(one.id) },
    { label: showInFolderLabel(), icon: "folder-open", disabled: !one, onSelect: () => one && actions.reveal(one.id) },
    ...(destino.length ? [{ separator: true } as MenuEntry, ...destino] : []),
    ...tools,
    { separator: true },
    { label: t("Resume"), icon: "resume", disabled: !list.some((i) => canResume(i.status) || i.status === "queued"), onSelect: () => actions.resume(ids) },
    { label: t("Pause"), icon: "pause", kbd: "Space", disabled: !list.some((i) => canPause(i.status)), onSelect: () => actions.pause(ids) },
    {
      label: t("Download again"),
      icon: "download-again",
      // Starting over replaces a finished file that's still on disk: ask first, then.
      onSelect: () => (list.some((i) => i.status === "completed" && !st.missing[i.id]) ? ui.openDialog({ kind: "redownload", ids }) : actions.redownload(ids)),
    },
    { label: t("Refresh download address…"), icon: "refresh-url", disabled: !one || done, onSelect: () => one && ui.openDialog({ kind: "refreshUrl", id: one.id }) },
    { label: t("Speed limit…"), icon: "speed-limiter", onSelect: () => ui.openDialog({ kind: "speedLimit", ids }) },
    { separator: true },
    { label: t("Move to folder…"), icon: "folder-open", onSelect: () => void actions.moveToFolder(ids) },
    { label: t("Move to category"), icon: "tag", submenu: categoryEntries },
    { label: t("Move to queue"), icon: "queue", submenu: queueEntries },
    { label: t("Move up in queue"), icon: "chevron-up", disabled: !inQueue, onSelect: () => actions.moveInQueue(ids, -1) },
    { label: t("Move down in queue"), icon: "chevron-down", disabled: !inQueue, onSelect: () => actions.moveInQueue(ids, 1) },
    { separator: true },
    { label: ids.length > 1 ? t("Copy links") : t("Copy link"), icon: "copy", kbd: "Ctrl C", onSelect: () => void actions.copyLinks(ids) },
    { label: t("Details"), icon: "activity", disabled: !one, onSelect: () => one && actions.drawer(one.id) },
    {
      label: t("Keep in list"),
      icon: "lock-closed",
      checked: list.length > 0 && list.every((i) => i.pinned),
      onSelect: () => void attempt(api.setPinned(ids, !list.every((i) => i.pinned)), t("Could not change the download")),
    },
    { label: propertiesLabel(), icon: "properties", kbd: "F2", disabled: !one, onSelect: () => one && ui.openDialog({ kind: "properties", id: one.id }) },
    { separator: true },
    { label: t("Delete"), icon: "delete", kbd: "Del", danger: true, onSelect: () => actions.requestDelete(ids) },
    { label: t("Delete with files…"), icon: "delete-completed", danger: true, onSelect: () => actions.requestDelete(ids, true) },
  ];
}
