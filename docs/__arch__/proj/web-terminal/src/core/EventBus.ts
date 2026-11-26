type ErasedHandler = (payload: unknown) => void;

export class EventBus<TEvents extends Record<string, unknown>> {
  #listeners = new Map<keyof TEvents, Set<ErasedHandler>>();

  public emit<K extends keyof TEvents>(event: K, payload: TEvents[K]): void {
    const bucket = this.#listeners.get(event);
    if (bucket === undefined) {
      return;
    }

    for (const handler of [...bucket]) {
      handler(payload);
    }
  }

  public on<K extends keyof TEvents>(
    event: K,
    handler: (payload: TEvents[K]) => void,
  ): () => void {
    let bucket = this.#listeners.get(event);
    if (bucket === undefined) {
      bucket = new Set<ErasedHandler>();
      this.#listeners.set(event, bucket);
    }

    const erased = handler as ErasedHandler;
    bucket.add(erased);

    return (): void => {
      bucket.delete(erased);
      if (bucket.size === 0) {
        this.#listeners.delete(event);
      }
    };
  }

  public clear(): void {
    this.#listeners.clear();
  }
}
