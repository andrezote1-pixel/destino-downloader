// Path helpers shared by windows and panes.

import { useApp } from "./store";

export function fullPath(dir: string, name: string): string {
  const sep = dir.includes("\\") ? "\\" : "/";
  return dir.endsWith(sep) ? `${dir}${name}` : `${dir}${sep}${name}`;
}

/** The folder "Put it in its own folder" makes for a file (#223): its name without the extension
 *  (`Example.zip` → `Example`), without the dots and spaces Windows can't end a folder name with.
 *  Destino Downloader: parts of one archive share a folder (`curso.part2.rar`, `backup.7z.001` →
 *  `curso`, `backup`), the same rule as the core's `categories::folder_for_file`. */
export function ownFolderName(fileName: string): string {
  let stem = fileName.replace(/\.\d{3}$/, "");
  stem = stem.replace(/\.[^./\\]{1,12}$/, "");
  stem = stem.replace(/\.part\d+$/i, "").replace(/[. ]+$/, "").trim();
  return stem || fileName || "Download";
}

/** Where a category's files go when the user hasn't picked a folder explicitly. */
export function folderFor(categoryId: string, fallback: string): string {
  const st = useApp.getState();
  const cat = st.categories.find((c) => c.id === categoryId);
  const s = st.settings?.downloads;
  if (cat?.saveDir) return cat.saveDir;
  if (!s) return fallback;
  if (!s.useCategoryFolders || !cat) return s.defaultDir;
  const sep = s.defaultDir.includes("\\") ? "\\" : "/";
  return `${s.defaultDir.replace(/[\/]+$/, "")}${sep}${cat.name}`;
}
