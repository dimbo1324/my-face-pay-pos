import { SafeStorage } from "../core/SafeStorage.ts";
import { DEFAULT_LOCALE, isSupportedLocale } from "./languages.ts";
import type { SupportedLocale } from "./languages.ts";
import type { TranslationDictionary, TranslationKey } from "./TranslationDictionary.ts";
import { en } from "./locales/en.ts";
import { esUY } from "./locales/esUY.ts";
import { ru } from "./locales/ru.ts";

const LOCALE_STORAGE_KEY = "facepay-log-terminal-locale";

const DICTIONARIES: Readonly<Record<SupportedLocale, TranslationDictionary>> = {
  en,
  ru,
  "es-UY": esUY,
};

const VALID_KEYS: ReadonlySet<string> = new Set<string>(Object.keys(en));

export type TranslationVars = Readonly<Record<string, string | number>>;

export class I18nService {
  readonly #storage: SafeStorage;
  readonly #listeners = new Set<(locale: SupportedLocale) => void>();
  #locale: SupportedLocale;

  public constructor(storage: SafeStorage = new SafeStorage(), initialLocale?: SupportedLocale) {
    this.#storage = storage;

    if (initialLocale !== undefined) {
      this.#locale = initialLocale;
    } else {
      const saved = this.#storage.read(LOCALE_STORAGE_KEY);
      this.#locale = saved !== null && isSupportedLocale(saved) ? saved : DEFAULT_LOCALE;
    }

    this.#syncDocumentLang();
  }

  public get locale(): SupportedLocale {
    return this.#locale;
  }

  public static isTranslationKey(key: string): key is TranslationKey {
    return VALID_KEYS.has(key);
  }

  public static getDictionary(locale: SupportedLocale): TranslationDictionary {
    return DICTIONARIES[locale];
  }

  public setLocale(locale: SupportedLocale): void {
    if (this.#locale === locale) {
      return;
    }

    this.#locale = locale;
    this.#storage.write(LOCALE_STORAGE_KEY, locale);
    this.#syncDocumentLang();

    for (const listener of [...this.#listeners]) {
      listener(locale);
    }
  }

  public t<K extends TranslationKey>(key: K, vars?: TranslationVars): string {
    const template = DICTIONARIES[this.#locale][key] ?? en[key];
    if (vars === undefined) {
      return template;
    }

    return template.replace(/\{(\w+)\}/g, (match, token: string) => {
      const value = vars[token];
      return value === undefined ? match : String(value);
    });
  }

  public subscribe(listener: (locale: SupportedLocale) => void): () => void {
    this.#listeners.add(listener);
    return (): void => {
      this.#listeners.delete(listener);
    };
  }

  #syncDocumentLang(): void {
    if (typeof document !== "undefined" && document.documentElement !== null) {
      document.documentElement.lang = this.#locale;
    }
  }
}
