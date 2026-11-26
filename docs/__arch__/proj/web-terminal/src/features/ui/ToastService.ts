export type ToastKind = "info" | "ok" | "warn" | "error";

export interface ToastItem {
  readonly id: number;
  readonly message: string;
  readonly kind: ToastKind;
  readonly durationMs: number;
}

export type ToastEvent =
  | { readonly type: "push"; readonly toast: ToastItem }
  | { readonly type: "dismiss"; readonly id: number }
  | { readonly type: "clear" };

const DEFAULT_TOAST_DURATION_MS = 3800;

export class ToastService {
  readonly #listeners = new Set<(event: ToastEvent) => void>();
  #nextId = 1;

  public show(
    message: string,
    kind: ToastKind = "info",
    durationMs = DEFAULT_TOAST_DURATION_MS,
  ): number {
    const id = this.#nextId;
    this.#nextId += 1;

    const toast: ToastItem = {
      id,
      message,
      kind,
      durationMs,
    };

    this.#emit({ type: "push", toast });
    return id;
  }

  public dismiss(id: number): void {
    this.#emit({ type: "dismiss", id });
  }

  public clear(): void {
    this.#emit({ type: "clear" });
  }

  public subscribe(listener: (event: ToastEvent) => void): () => void {
    this.#listeners.add(listener);
    return (): void => {
      this.#listeners.delete(listener);
    };
  }

  #emit(event: ToastEvent): void {
    for (const listener of [...this.#listeners]) {
      listener(event);
    }
  }
}
