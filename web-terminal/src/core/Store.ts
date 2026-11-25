type KeyListener<TValue> = (value: TValue, prev: TValue) => void;
type ErasedKeyListener = (value: unknown, prev: unknown) => void;

export interface SubscribeOptions {
  readonly immediate?: boolean;
}

export class Store<TState extends Record<string, unknown>> {
  #state: TState;
  #keyListeners = new Map<keyof TState, Set<ErasedKeyListener>>();
  #anyListeners = new Set<() => void>();

  public constructor(initialState: TState) {
    this.#state = { ...initialState };
  }

  public get snapshot(): Readonly<TState> {
    return this.#state;
  }

  public get<K extends keyof TState>(key: K): TState[K] {
    return this.#state[key];
  }

  public set<K extends keyof TState>(key: K, value: TState[K]): void {
    const prev = this.#state[key];
    if (Object.is(prev, value)) {
      return;
    }

    this.#state = { ...this.#state, [key]: value };
    this.#notifyKey(key, value, prev);
    this.#notifyAny();
  }

  public update(patch: Partial<TState>): void {
    const changed: Array<{
      readonly key: keyof TState;
      readonly next: unknown;
      readonly prev: unknown;
    }> = [];

    const nextState: TState = { ...this.#state };

    for (const key of Object.keys(patch) as Array<keyof TState>) {
      if (!Object.prototype.hasOwnProperty.call(patch, key)) {
        continue;
      }

      const nextValue = patch[key] as TState[keyof TState];
      const prevValue = this.#state[key];

      if (!Object.is(prevValue, nextValue)) {
        nextState[key] = nextValue;
        changed.push({ key, next: nextValue, prev: prevValue });
      }
    }

    if (changed.length === 0) {
      return;
    }

    this.#state = nextState;

    for (const change of changed) {
      this.#notifyKey(change.key, change.next, change.prev);
    }

    this.#notifyAny();
  }

  public subscribe<K extends keyof TState>(
    key: K,
    listener: KeyListener<TState[K]>,
    options?: SubscribeOptions,
  ): () => void {
    let bucket = this.#keyListeners.get(key);
    if (bucket === undefined) {
      bucket = new Set<ErasedKeyListener>();
      this.#keyListeners.set(key, bucket);
    }

    const erased = listener as ErasedKeyListener;
    bucket.add(erased);

    if (options?.immediate === true) {
      const current = this.#state[key];
      listener(current, current);
    }

    return (): void => {
      bucket.delete(erased);
      if (bucket.size === 0) {
        this.#keyListeners.delete(key);
      }
    };
  }

  public subscribeAny(listener: () => void): () => void {
    this.#anyListeners.add(listener);
    return (): void => {
      this.#anyListeners.delete(listener);
    };
  }

  #notifyKey(key: keyof TState, value: unknown, prev: unknown): void {
    const bucket = this.#keyListeners.get(key);
    if (bucket === undefined) {
      return;
    }

    for (const listener of [...bucket]) {
      listener(value, prev);
    }
  }

  #notifyAny(): void {
    for (const listener of [...this.#anyListeners]) {
      listener();
    }
  }
}
