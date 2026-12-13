// Destino: the formats a download can be converted into (same table as crates/prism-core/src/convert.rs).

import { t } from "./i18n";

export interface ConvertChoice {
  to: string;
  ipad: boolean;
}

const TARGETS: Record<string, string[]> = {
  pdf: ["docx", "epub", "txt"],
  doc: ["pdf", "docx", "epub", "odt", "txt"],
  docx: ["pdf", "epub", "odt", "txt"],
  docm: ["pdf", "docx", "epub", "odt", "txt"],
  dot: ["pdf", "docx", "epub", "odt", "txt"],
  dotx: ["pdf", "docx", "epub", "odt", "txt"],
  odt: ["pdf", "docx", "epub", "txt"],
  rtf: ["pdf", "docx", "epub", "odt", "txt"],
  wpd: ["pdf", "docx", "epub", "odt", "txt"],
  wps: ["pdf", "docx", "epub", "odt", "txt"],
  txt: ["epub", "docx", "pdf"],
  md: ["epub", "docx", "pdf"],
  markdown: ["epub", "docx", "pdf"],
  htm: ["epub", "docx", "pdf"],
  html: ["epub", "docx", "pdf"],
  fb2: ["epub", "docx", "pdf"],
  xlsx: ["csv", "pdf", "ods", "xls"],
  xlsm: ["csv", "pdf", "ods", "xls"],
  xlsb: ["csv", "pdf", "ods", "xls"],
  xls: ["xlsx", "csv", "pdf", "ods"],
  ods: ["xlsx", "csv", "pdf", "xls"],
  csv: ["xlsx", "pdf", "ods", "xls"],
  pptx: ["pdf"],
  ppt: ["pdf", "pptx"],
  pptm: ["pdf", "pptx"],
  pps: ["pdf", "pptx"],
  ppsx: ["pdf", "pptx"],
  odp: ["pdf", "pptx"],
};

export const extensionOf = (name: string) => (/\.([^./\\]+)$/.exec(name)?.[1] ?? "").toLowerCase();

/** What `ext` can become (the core skips a target equal to the file's own format). */
export function convertTargets(name: string): string[] {
  return TARGETS[extensionOf(name)] ?? [];
}

/** Files the iPad's Books app keeps as they are. */
export const isIpadReady = (name: string) => ["epub", "pdf"].includes(extensionOf(name));

export function formatLabel(to: string): string {
  switch (to) {
    case "docx":
      return t("Word (.docx), editable");
    case "pdf":
      return t("PDF");
    case "epub":
      return t("EPUB book (Kindle, Kobo…)");
    case "txt":
      return t("Plain text (.txt)");
    case "odt":
      return t("OpenDocument text (.odt)");
    case "xlsx":
      return t("Excel (.xlsx)");
    case "xls":
      return t("Excel 97-2003 (.xls)");
    case "csv":
      return t("CSV (.csv)");
    case "ods":
      return t("OpenDocument spreadsheet (.ods)");
    case "pptx":
      return t("PowerPoint (.pptx)");
    default:
      return `.${to}`;
  }
}

/** The options of the "Convert to" list for a file: "" = keep it as it is; "ipad" = book for the iPad. */
export function convertOptions(name: string): { value: string; label: string }[] {
  const targets = convertTargets(name);
  const ext = extensionOf(name);
  if (!targets.length && ext !== "epub") return [];
  const opts = [{ value: "", label: t("Keep as it is (.{ext})", { ext: ext || "?" }) }];
  if (ext === "epub") opts.push({ value: "ipad", label: t("Send to the iPad (Books app)") });
  else if (targets.includes("epub")) opts.push({ value: "ipad", label: t("Book for the iPad (Books app)") });
  for (const to of targets) opts.push({ value: to, label: formatLabel(to) });
  return opts;
}

export function choiceOf(value: string): ConvertChoice | undefined {
  if (!value) return undefined;
  return value === "ipad" ? { to: "epub", ipad: true } : { to: value, ipad: false };
}

/** The name the converted file will have. */
export function convertedName(name: string, value: string): string {
  const c = choiceOf(value);
  if (!c) return name;
  return name.replace(/\.[^./\\]+$/, "") + "." + c.to;
}
