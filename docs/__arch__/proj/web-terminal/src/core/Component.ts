export abstract class Component<TRoot extends HTMLElement = HTMLElement> {
  public readonly root: TRoot;

  #abortController = new AbortController();
  #disposers: Array<() => void> = [];
  #mounted = false;

  public constructor(root: TRoot) {
    this.root = root;
  }

  public get isMounted(): boolean {
    return this.#mounted;
  }

  public get signal(): AbortSignal {
    return this.#abortController.signal;
  }

  protected on<K extends keyof HTMLElementEventMap>(
    target: HTMLElement,
    type: K,
    handler: (event: HTMLElementEventMap[K]) => void,
    options?: AddEventListenerOptions,
  ): this;
  protected on<K extends keyof WindowEventMap>(
    target: Window,
    type: K,
    handler: (event: WindowEventMap[K]) => void,
    options?: AddEventListenerOptions,
  ): this;
  protected on<K extends keyof DocumentEventMap>(
    target: Document,
    type: K,
    handler: (event: DocumentEventMap[K]) => void,
    options?: AddEventListenerOptions,
  ): this;
  protected on(
    target: EventTarget,
    type: string,
    handler: EventListenerOrEventListenerObject,
    options?: AddEventListenerOptions,
  ): this;
  protected on(
    target: EventTarget,
    type: string,
    handler: unknown,
    options?: AddEventListenerOptions,
  ): this {
    const listenerOptions: AddEventListenerOptions =
      options === undefined
        ? { signal: this.#abortController.signal }
        : { ...options, signal: this.#abortController.signal };

    target.addEventListener(type, handler as EventListenerOrEventListenerObject, listenerOptions);
    return this;
  }

  protected own(disposer: () => void): () => void {
    this.#disposers.push(disposer);
    return disposer;
  }

  public mount(): this {
    if (this.#mounted) {
      return this;
    }

    if (this.#abortController.signal.aborted) {
      this.#abortController = new AbortController();
    }

    this.#mounted = true;
    this.onMount();
    return this;
  }

  protected abstract onMount(): void;

  protected onDestroy(): void {}

  public destroy(): void {
    if (!this.#mounted && this.#disposers.length === 0) {
      return;
    }

    if (this.#mounted) {
      this.onDestroy();
      this.#mounted = false;
    }

    this.#abortController.abort();

    for (let index = this.#disposers.length - 1; index >= 0; index -= 1) {
      const dispose = this.#disposers[index];
      if (dispose !== undefined) {
        dispose();
      }
    }

    this.#disposers = [];
  }
}
