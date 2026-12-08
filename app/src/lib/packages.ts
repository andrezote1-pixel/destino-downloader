// Destino: links added together grouped into packages, as JDownloader does — the parts of one
// archive (curso.part1.rar, curso.part2.rar…) and files with the same name go in one package,
// which downloads into its own folder.

/** The package name of a file: its name without extension, volume number or part number. */
export function packageName(fileName: string): string {
  let name = fileName.trim().replace(/[?#].*$/, "");
  // filme.7z.001 / filme.zip.002 / filme.001
  name = name.replace(/\.\d{3}$/i, "");
  // curso.r00 … curso.r99 (old RAR volumes)
  name = name.replace(/\.r\d{2}$/i, "");
  // curso.part1.rar / curso.part01.rar
  name = name.replace(/\.part\d+\.rar$/i, "");
  // filme.z01 (split zip)
  name = name.replace(/\.z\d{2}$/i, "");
  // last extension (and .tar of .tar.gz)
  name = name.replace(/(\.tar)?\.[a-z0-9]{1,5}$/i, "");
  // "Aula 3 - parte 2" keeps its name; trailing dots and spaces aren't allowed in Windows folders.
  name = name.replace(/[. ]+$/, "").trim();
  return name || "Pacote";
}

export interface Package<T> {
  key: string;
  name: string;
  entries: T[];
}

/** Groups entries into packages by name, in the order they first appear. */
export function groupPackages<T>(entries: T[], nameOf: (e: T) => string): Package<T>[] {
  const out: Package<T>[] = [];
  const byKey = new Map<string, Package<T>>();
  for (const e of entries) {
    const name = packageName(nameOf(e));
    const key = name.toLowerCase();
    let p = byKey.get(key);
    if (!p) {
      p = { key, name, entries: [] };
      byKey.set(key, p);
      out.push(p);
    }
    p.entries.push(e);
  }
  return out;
}
