import { SafeStorage } from "../core/SafeStorage.ts";
import type { ThemeMode } from "../domain/types.ts";

const THEME_STORAGE_KEY = "facepay-log-terminal-theme";

function isThemeMode(value: string): value is ThemeMode {
  return value === "dark" || value === "light";
}

export class ThemeService {
  readonly #storage: SafeStorage;
  readonly #listeners = new Set<(theme: ThemeMode) => void>();
  #theme: ThemeMode;

  public constructor(storage: SafeStorage = new SafeStorage(), defaultTheme: ThemeMode = "dark") {
    this.#storage = storage;
    const saved = this.#storage.read(THEME_STORAGE_KEY);
    this.#theme = saved !== null && isThemeMode(saved) ? saved : defaultTheme;
    this.#applyToDocument();
  }

  public get theme(): ThemeMode {
    return this.#theme;
  }

  public setTheme(theme: ThemeMode): void {
    if (this.#theme === theme) {
      return;
    }

    this.#theme = theme;
    this.#storage.write(THEME_STORAGE_KEY, theme);
    this.#applyToDocument();

    for (const listener of [...this.#listeners]) {
      listener(theme);
    }
  }

  public toggle(): ThemeMode {
    const next: ThemeMode = this.#theme === "dark" ? "light" : "dark";
    this.setTheme(next);
    return next;
  }

  public subscribe(listener: (theme: ThemeMode) => void): () => void {
    this.#listeners.add(listener);
    return (): void => {
      this.#listeners.delete(listener);
    };
  }

  #applyToDocument(): void {
    if (typeof document !== "undefined" && document.documentElement !== null) {
      document.documentElement.dataset["theme"] = this.#theme;
    }
  }
}
