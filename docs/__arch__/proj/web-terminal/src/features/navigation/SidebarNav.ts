import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { qs, qsa } from "../../core/Dom.ts";
import type { ViewId } from "../../domain/types.ts";
import type { TranslationKey } from "../../i18n/TranslationDictionary.ts";

const VALID_VIEWS: ReadonlySet<string> = new Set<ViewId>([
  "overview",
  "services",
  "pipeline",
  "terminal",
  "traces",
  "files",
  "settings",
]);

const VIEW_LABEL_KEYS: Readonly<Record<ViewId, TranslationKey>> = {
  overview: "nav.overview",
  services: "nav.services",
  pipeline: "nav.pipeline",
  terminal: "nav.terminal",
  traces: "nav.traces",
  files: "nav.files",
  settings: "nav.settings",
};

function isViewId(value: string): value is ViewId {
  return VALID_VIEWS.has(value);
}

export class SidebarNav extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  #navButtons: readonly HTMLButtonElement[] = [];
  #headingEl: HTMLElement | null = null;
  #errorsBadge: HTMLElement | null = null;
  #tracesBadge: HTMLElement | null = null;
  #filesBadge: HTMLElement | null = null;

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.#navButtons = qsa<HTMLButtonElement>("[data-nav-view]", this.root);
    this.#headingEl = qs<HTMLElement>(".sidebar__heading", this.root);
    this.#errorsBadge = qs<HTMLElement>("#nav-badge-errors", this.root);
    this.#tracesBadge = qs<HTMLElement>("#nav-badge-traces", this.root);
    this.#filesBadge = qs<HTMLElement>("#nav-badge-files", this.root);

    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const navBtn = target?.closest<HTMLButtonElement>("[data-nav-view]");
      if (navBtn === null || navBtn === undefined) {
        return;
      }

      const rawView = navBtn.dataset["navView"];
      if (rawView !== undefined && isViewId(rawView)) {
        this.#ctx.store.setActiveView(rawView);
      }
    });

    this.own(this.#ctx.store.subscribe("activeView", () => this.#renderActive()));
    this.own(this.#ctx.store.subscribe("errorCount", () => this.#renderBadges()));
    this.own(this.#ctx.store.subscribe("traces", () => this.#renderBadges()));
    this.own(this.#ctx.store.subscribe("files", () => this.#renderBadges()));
    this.own(this.#ctx.i18n.subscribe(() => this.#renderLabels()));

    this.#renderActive();
    this.#renderBadges();
    this.#renderLabels();
  }

  #renderActive(): void {
    const activeView = this.#ctx.store.get("activeView");

    for (const button of this.#navButtons) {
      const isActive = button.dataset["navView"] === activeView;
      button.classList.toggle("is-active", isActive);
      if (isActive) {
        button.setAttribute("aria-current", "page");
      } else {
        button.removeAttribute("aria-current");
      }
    }
  }

  #renderBadges(): void {
    const errorCount = this.#ctx.store.get("errorCount");
    const tracesCount = this.#ctx.store.get("traces").length;
    const filesCount = this.#ctx.store.get("files").length;

    SidebarNav.#setBadgeCount(this.#errorsBadge, errorCount);
    SidebarNav.#setBadgeCount(this.#tracesBadge, tracesCount);
    SidebarNav.#setBadgeCount(this.#filesBadge, filesCount);
  }

  #renderLabels(): void {
    if (this.#headingEl !== null) {
      this.#headingEl.textContent = this.#ctx.i18n.t("nav.sectionWorkspace");
    }

    for (const button of this.#navButtons) {
      const view = button.dataset["navView"];
      if (view === undefined || !isViewId(view)) {
        continue;
      }

      const key = VIEW_LABEL_KEYS[view];
      button.setAttribute("title", this.#ctx.i18n.t(key));
    }
  }

  static #setBadgeCount(element: HTMLElement | null, count: number): void {
    if (element === null) {
      return;
    }

    if (count > 0) {
      element.textContent = count > 999 ? "999+" : String(count);
      element.classList.remove("is-empty");
    } else {
      element.textContent = "";
      element.classList.add("is-empty");
    }
  }
}
