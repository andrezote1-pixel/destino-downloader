// UI translations. The keys are the English texts themselves, so `t()` falls back to the
// English text for anything a language doesn't have (and texts that come from the core can
// be passed through `t()` too). Catalogs live in `src/locales/<code>.json`:
//
//   "Pause all": "Vše pozastavit"
//   "{count} files": { "one": "{count} soubor", "few": "{count} soubory", "other": "{count} souborů" }
//
// Plural entries are picked with Intl.PluralRules by the `count` variable; `en.json` holds the
// English plural forms. `i18n.test.ts` checks that every catalog covers every key the code uses.

import { createElement, Fragment, type ReactNode } from "react";
import en from "../locales/en.json";
import pt from "../locales/pt.json";

export type PluralEntry = Partial<Record<Intl.LDMLPluralRule, string>>;
export type Catalog = Record<string, string | PluralEntry>;

/** Destino Downloader: a interface existe só em português do Brasil. */
export const LANGUAGES = [{ code: "pt", name: "Português (Brasil)" }] as const;

export type Language = (typeof LANGUAGES)[number]["code"];

/** `en` guarda só as formas de plural em inglês (as chaves); `pt` é o idioma da interface. */
export const CATALOGS: Record<Language | "en", Catalog> = { en, pt };

// "en" só até a interface aplicar o idioma (e nos testes); depois é sempre "pt".
let current: Language | "en" = "en";
let plurals = new Intl.PluralRules("en");

/** Sempre português do Brasil, qualquer que seja a configuração ou o idioma do sistema. */
export function resolveLanguage(_setting?: string | undefined, _preferred?: readonly string[]): Language {
  return "pt";
}

/** Switches the UI language (from the setting); returns the language now in use. */
export function setLanguage(setting: string | undefined): Language {
  const lang = resolveLanguage(setting);
  if (current !== lang) {
    current = lang;
    plurals = new Intl.PluralRules("pt-BR");
  }
  if (typeof document !== "undefined") {
    document.documentElement.lang = "pt-BR";
    document.documentElement.dir = "ltr";
  }
  return lang;
}

export function getLanguage(): Language | "en" {
  return current;
}

/** Locale for dates and times: the UI language, with Western digits like the rest of the UI. */
export function getLocale(): string {
  return current === "pt" ? "pt-BR" : "en";
}

type Vars = Record<string, string | number>;

function lookup(key: string, vars?: Vars): string {
  const entry = CATALOGS[current][key] ?? CATALOGS.en[key] ?? key;
  if (typeof entry === "string") return entry;
  const n = Number(vars?.count ?? 0);
  const form = entry[plurals.select(n)] ?? entry.other;
  // A language without this plural entry falls back to the English forms.
  return form ?? (CATALOGS.en[key] as PluralEntry | undefined)?.[n === 1 ? "one" : "other"] ?? key;
}

/** The text for `key` in the current language, with `{name}` placeholders filled in. */
export function t(key: string, vars?: Vars): string {
  const text = lookup(key, vars);
  return vars ? text.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m)) : text;
}

/** Marks a text for translation where it's defined (module-level tables); show it with `t()`. */
export const tk = (key: string): string => key;

/** Like `t`, but placeholders can be React nodes (links, bold text, buttons). */
export function tr(key: string, vars: Record<string, ReactNode>): ReactNode {
  const count = vars.count;
  const text = lookup(key, typeof count === "number" || typeof count === "string" ? { count } : undefined);
  return text.split(/(\{\w+\})/).map((part, i) => {
    const name = /^\{(\w+)\}$/.exec(part)?.[1];
    return createElement(Fragment, { key: i }, name && name in vars ? vars[name] : part);
  });
}
