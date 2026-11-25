const PROBE_KEY = "__facepay_storage_probe__";

export class SafeStorage {
  readonly #fallback = new Map<string, string>();
  readonly #backend: Storage | null;

  public constructor(storage?: Storage | null) {
    if (storage !== undefined) {
      this.#backend = storage;
      return;
    }

    this.#backend = SafeStorage.#resolveBrowserStorage();
  }

  public read(key: string): string | null {
    if (this.#backend !== null) {
      try {
        return this.#backend.getItem(key);
      } catch {
        return this.#fallback.get(key) ?? null;
      }
    }

    return this.#fallback.get(key) ?? null;
  }

  public write(key: string, value: string): void {
    if (this.#backend !== null) {
      try {
        this.#backend.setItem(key, value);
        return;
      } catch {
        this.#fallback.set(key, value);
        return;
      }
    }

    this.#fallback.set(key, value);
  }

  public remove(key: string): void {
    if (this.#backend !== null) {
      try {
        this.#backend.removeItem(key);
      } catch {
        this.#fallback.delete(key);
      }
    }

    this.#fallback.delete(key);
  }

  static #resolveBrowserStorage(): Storage | null {
    try {
      if (typeof window === "undefined" || !("localStorage" in window)) {
        return null;
      }

      const candidate = window.localStorage;
      candidate.setItem(PROBE_KEY, "1");
      candidate.removeItem(PROBE_KEY);
      return candidate;
    } catch {
      return null;
    }
  }
}
