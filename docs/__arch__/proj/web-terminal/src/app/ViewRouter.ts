import { qsa } from "../core/Dom.ts";
import type { ViewId } from "../domain/types.ts";
import type { TerminalStore } from "../services/TerminalStore.ts";

const VALID_VIEWS: ReadonlySet<string> = new Set<ViewId>([
  "overview",
  "services",
  "pipeline",
  "terminal",
  "traces",
  "files",
  "settings",
]);

function parseHashView(hash: string): ViewId | null {
  const cleaned = hash.replace(/^#\/?/, "").trim().toLowerCase();
  if (VALID_VIEWS.has(cleaned)) {
    return cleaned as ViewId;
  }
  return null;
}

export class ViewRouter {
  readonly #store: TerminalStore;
  readonly #stageRoot: ParentNode;
  #abortController: AbortController | null = null;
  #unsubStore: (() => void) | null = null;
  #started = false;

  public constructor(store: TerminalStore, stageRoot: ParentNode = document) {
    this.#store = store;
    this.#stageRoot = stageRoot;
  }

  public start(): void {
    if (this.#started) {
      return;
    }

    this.#started = true;
    this.#abortController = new AbortController();

    const fromHash = parseHashView(window.location.hash);
    if (fromHash !== null) {
      this.#store.setActiveView(fromHash);
    }

    this.#unsubStore = this.#store.subscribe(
      "activeView",
      (view) => {
        this.#applyView(view);
      },
      { immediate: true },
    );

    window.addEventListener(
      "hashchange",
      () => {
        const nextView = parseHashView(window.location.hash);
        if (nextView !== null && nextView !== this.#store.get("activeView")) {
          this.#store.setActiveView(nextView);
        }
      },
      { signal: this.#abortController.signal },
    );
  }

  public navigate(view: ViewId): void {
    this.#store.setActiveView(view);
  }

  public destroy(): void {
    this.#started = false;
    this.#unsubStore?.();
    this.#unsubStore = null;
    this.#abortController?.abort();
    this.#abortController = null;
  }

  #applyView(activeView: ViewId): void {
    const sections = qsa<HTMLElement>("section[data-view]", this.#stageRoot);
    for (const section of sections) {
      const viewName = section.dataset["view"];
      const isActive = viewName === activeView;
      section.classList.toggle("is-active", isActive);
      section.classList.toggle("is-hidden", !isActive);
      section.setAttribute("aria-hidden", isActive ? "false" : "true");
    }

    if (typeof document !== "undefined" && document.body !== null) {
      document.body.dataset["activeView"] = activeView;
    }

    const expectedHash = `#${activeView}`;
    if (window.location.hash !== expectedHash) {
      try {
        window.history.replaceState(null, "", expectedHash);
      } catch {
        window.location.hash = expectedHash;
      }
    }
  }
}
