import type { SafeStorage } from "../core/SafeStorage.ts";

const STORAGE_KEY = "facepay.terminal.layout.v1";
export const MIN_SPLIT_PCT = 22;
export const MAX_SPLIT_PCT = 78;
export const DEFAULT_SPLIT_PCT = 50;

interface PersistedLayout {
  readonly dismissed?: unknown;
  readonly wide?: unknown;
  readonly splits?: unknown;
}

export function clampSplitPct(pct: number, fallback = DEFAULT_SPLIT_PCT): number {
  const source = Number.isFinite(pct) ? pct : fallback;
  const clamped = Math.min(MAX_SPLIT_PCT, Math.max(MIN_SPLIT_PCT, source));
  return Math.round(clamped * 10) / 10;
}

export class LayoutPreferences {
  readonly #storage: SafeStorage;
  readonly #dismissed = new Set<string>();
  readonly #wide = new Set<string>();
  readonly #splits = new Map<string, number>();
  readonly #listeners = new Set<() => void>();

  public constructor(storage: SafeStorage) {
    this.#storage = storage;
    this.#load();
  }

  public dismissTile(id: string): void {
    const key = id.trim();
    if (key.length === 0 || this.#dismissed.has(key)) {
      return;
    }

    this.#dismissed.add(key);
    this.#persist();
    this.#emit();
  }

  public isDismissed(id: string): boolean {
    return this.#dismissed.has(id);
  }

  public hiddenCountForPrefix(prefix: string): number {
    let count = 0;
    for (const id of this.#dismissed) {
      if (id.startsWith(prefix)) {
        count += 1;
      }
    }
    return count;
  }

  public restoreByPrefix(prefix: string): void {
    let removed = false;
    for (const id of Array.from(this.#dismissed)) {
      if (id.startsWith(prefix)) {
        this.#dismissed.delete(id);
        removed = true;
      }
    }

    if (removed) {
      this.#persist();
      this.#emit();
    }
  }

  public toggleWideTile(id: string): void {
    const key = id.trim();
    if (key.length === 0) {
      return;
    }

    if (this.#wide.has(key)) {
      this.#wide.delete(key);
    } else {
      this.#wide.add(key);
    }

    this.#persist();
    this.#emit();
  }

  public isWideTile(id: string): boolean {
    return this.#wide.has(id);
  }

  public getSplitRatio(splitId: string, fallbackPct: number): number {
    const stored = this.#splits.get(splitId);
    if (stored !== undefined) {
      return stored;
    }
    return clampSplitPct(fallbackPct);
  }

  public setSplitRatio(splitId: string, pct: number): void {
    const key = splitId.trim();
    if (key.length === 0) {
      return;
    }

    const next = clampSplitPct(pct);
    if (this.#splits.get(key) === next) {
      return;
    }

    this.#splits.set(key, next);
    this.#persist();
    this.#emit();
  }

  public subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  }

  #load(): void {
    const raw = this.#storage.read(STORAGE_KEY);
    if (raw === null || raw.trim().length === 0) {
      return;
    }

    try {
      const parsed = JSON.parse(raw) as PersistedLayout;
      if (typeof parsed !== "object" || parsed === null) {
        return;
      }

      if (Array.isArray(parsed.dismissed)) {
        for (const item of parsed.dismissed) {
          if (typeof item === "string" && item.trim().length > 0) {
            this.#dismissed.add(item);
          }
        }
      }

      if (Array.isArray(parsed.wide)) {
        for (const item of parsed.wide) {
          if (typeof item === "string" && item.trim().length > 0) {
            this.#wide.add(item);
          }
        }
      }

      if (typeof parsed.splits === "object" && parsed.splits !== null && !Array.isArray(parsed.splits)) {
        for (const [key, value] of Object.entries(parsed.splits as Record<string, unknown>)) {
          if (typeof value === "number" && Number.isFinite(value)) {
            this.#splits.set(key, clampSplitPct(value));
          }
        }
      }
    } catch {
      // Ignore malformed persisted layout state
    }
  }

  #persist(): void {
    const splitsRecord: Record<string, number> = {};
    for (const [key, value] of this.#splits) {
      splitsRecord[key] = value;
    }

    const payload = {
      dismissed: Array.from(this.#dismissed),
      wide: Array.from(this.#wide),
      splits: splitsRecord,
    };

    this.#storage.write(STORAGE_KEY, JSON.stringify(payload));
  }

  #emit(): void {
    for (const listener of Array.from(this.#listeners)) {
      listener();
    }
  }
}
