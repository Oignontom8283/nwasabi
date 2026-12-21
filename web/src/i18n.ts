// The interface's languages: one file per language in `locales/`.
// Language choice, in order: `?lang=fr` in the address, the user's last choice, the browser's
// language, otherwise English.

import { createI18n } from "vue-i18n";
import en from "./locales/en.json";
import fr from "./locales/fr.json";

/** Offered languages: [code, name in its own language]. */
export const LOCALES = [
  ["fr", "Français"],
  ["en", "English"],
];
const CODES = LOCALES.map(([code]) => code);
const STORAGE_KEY = "nwasabi.lang";

/** The supported language code that matches `tag` (`fr-CA` → `fr`), or `undefined`. */
export function matchLocale(tag: string | null | undefined): string | undefined {
  const code = String(tag ?? "").toLowerCase().split(/[-_]/)[0];
  return CODES.includes(code) ? code : undefined;
}

function remembered() {
  try {
    return matchLocale(localStorage.getItem(STORAGE_KEY));
  } catch {
    return undefined; // storage unavailable: we do without
  }
}

export function detectLocale(search = location.search, languages = navigator.languages ?? []) {
  const asked = matchLocale(new URLSearchParams(search).get("lang"));
  if (asked) return asked;
  return remembered() ?? languages.map(matchLocale).find(Boolean) ?? "en";
}

export const i18n = createI18n({
  legacy: false,
  locale: detectLocale(),
  fallbackLocale: "en",
  messages: { fr, en },
});

document.documentElement.lang = i18n.global.locale.value;

/** Changes the language (and remembers it). */
export function setLocale(code: string): void {
  if (!CODES.includes(code)) return;
  i18n.global.locale.value = code as "fr" | "en";
  document.documentElement.lang = code;
  try {
    localStorage.setItem(STORAGE_KEY, code);
  } catch {
    /* nothing to do */
  }
}
