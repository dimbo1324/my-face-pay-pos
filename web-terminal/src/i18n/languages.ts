export type SupportedLocale = "en" | "ru" | "es-UY";

export const DEFAULT_LOCALE: SupportedLocale = "en";

export interface LocaleMetadata {
  readonly code: SupportedLocale;
  readonly shortLabel: string;
  readonly nativeName: string;
}

export const LOCALES: readonly LocaleMetadata[] = [
  {
    code: "en",
    shortLabel: "EN",
    nativeName: "English",
  },
  {
    code: "ru",
    shortLabel: "RU",
    nativeName: "Русский",
  },
  {
    code: "es-UY",
    shortLabel: "ES-UY",
    nativeName: "Español (UY)",
  },
] as const;

export function isSupportedLocale(value: string): value is SupportedLocale {
  return value === "en" || value === "ru" || value === "es-UY";
}
