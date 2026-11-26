import { useConsoleStore } from "@/store/useConsoleStore";
import { TRANSLATIONS } from "./index";
import type { Locale, Translations } from "./types";

export function useI18n(): {
  locale: Locale;
  t: Translations;
  setLocale: (locale: Locale) => void;
} {
  const locale = useConsoleStore((state) => state.locale);
  const setLocale = useConsoleStore((state) => state.setLocale);
  return {
    locale,
    t: TRANSLATIONS[locale],
    setLocale,
  };
}
