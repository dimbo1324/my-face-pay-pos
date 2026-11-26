import { en } from "./en";
import { esUY } from "./esUY";
import { ru } from "./ru";
import type { Locale, Translations } from "./types";

export const TRANSLATIONS: Record<Locale, Translations> = {
  en,
  ru,
  "es-UY": esUY,
};

export const LOCALE_OPTIONS: ReadonlyArray<{
  code: Locale;
  shortLabel: string;
  label: string;
}> = [
  { code: "en", shortLabel: "EN", label: "English" },
  { code: "ru", shortLabel: "RU", label: "Русский" },
  { code: "es-UY", shortLabel: "ES-UY", label: "Español (UY)" },
];

export type { Locale, Translations, WorkspaceLabel } from "./types";
