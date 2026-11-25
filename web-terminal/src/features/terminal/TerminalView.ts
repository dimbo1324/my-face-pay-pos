import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { qs } from "../../core/Dom.ts";
import { DEFAULT_SPLIT_PCT } from "../../services/LayoutPreferences.ts";
import { ResizableSplit } from "../ui/ResizableSplit.ts";
import { LogPane } from "./LogPane.ts";
import { TerminalTabBar } from "./TerminalTabBar.ts";

const TERMINAL_SPLIT_ID = "terminal-split";

export class TerminalView extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  #tabBar: TerminalTabBar | null = null;
  #panesEl: HTMLElement | null = null;
  #primaryPane: LogPane | null = null;
  #secondaryPane: LogPane | null = null;
  #gutterEl: HTMLElement | null = null;
  #splitAbort: AbortController | null = null;

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.root.innerHTML = `
      <div class="terminal-layout">
        <div class="terminal-tabs" data-role="tab-bar"></div>
        <div class="terminal-panes" data-role="panes"></div>
      </div>
    `;

    const tabBarRoot = qs<HTMLElement>("[data-role='tab-bar']", this.root);
    this.#panesEl = qs<HTMLElement>("[data-role='panes']", this.root);

    if (tabBarRoot !== null) {
      this.#tabBar = new TerminalTabBar(tabBarRoot, this.#ctx).mount();
    }

    this.own(this.#ctx.store.subscribe("activeTabId", () => this.#syncPanes()));
    this.own(this.#ctx.store.subscribe("secondaryTabId", () => this.#syncPanes()));
    this.own(this.#ctx.store.subscribe("splitView", () => this.#syncPanes()));
    this.own(this.#ctx.store.subscribe("tabs", () => this.#syncPanes()));
    this.own(this.#ctx.i18n.subscribe(() => this.#syncGutterLabel()));

    this.#syncPanes();
  }

  protected override onDestroy(): void {
    this.#detachSplit();
    this.#primaryPane?.destroy();
    this.#primaryPane = null;
    this.#secondaryPane?.destroy();
    this.#secondaryPane = null;
    this.#tabBar?.destroy();
    this.#tabBar = null;
  }

  #syncPanes(): void {
    if (this.#panesEl === null) {
      return;
    }

    const activeTab = this.#ctx.store.getActiveTab();
    const splitView = this.#ctx.store.get("splitView");
    const secondaryTab = splitView ? this.#ctx.store.getSecondaryTab() : null;
    const isActuallySplit = splitView && secondaryTab !== null && secondaryTab.id !== activeTab.id;

    this.#panesEl.classList.toggle("is-split", isActuallySplit);
    this.#panesEl.classList.toggle("split-resizable", isActuallySplit);

    if (this.#primaryPane === null) {
      const primaryRoot = document.createElement("div");
      this.#panesEl.appendChild(primaryRoot);
      this.#primaryPane = new LogPane(primaryRoot, this.#ctx, activeTab.id, true).mount();
    } else {
      this.#primaryPane.setBinding(activeTab.id, true);
    }

    if (isActuallySplit && secondaryTab !== null) {
      if (this.#gutterEl === null) {
        const gutter = document.createElement("div");
        gutter.className = "split-gutter";
        gutter.setAttribute("data-split-gutter", "");
        gutter.setAttribute("tabindex", "0");

        this.#gutterEl = gutter;
        this.#syncGutterLabel();
        this.#panesEl.appendChild(gutter);
      }

      if (this.#secondaryPane === null) {
        const secondaryRoot = document.createElement("div");
        this.#panesEl.appendChild(secondaryRoot);
        this.#secondaryPane = new LogPane(secondaryRoot, this.#ctx, secondaryTab.id, false).mount();
      } else {
        this.#secondaryPane.setBinding(secondaryTab.id, false);
        if (this.#gutterEl.nextElementSibling !== this.#secondaryPane.root) {
          this.#panesEl.insertBefore(this.#gutterEl, this.#secondaryPane.root);
        }
      }

      if (this.#splitAbort === null) {
        this.#splitAbort = new AbortController();
        ResizableSplit.attach(
          this.#panesEl,
          TERMINAL_SPLIT_ID,
          this.#ctx.layout,
          DEFAULT_SPLIT_PCT,
          this.#splitAbort.signal,
        );
      }
    } else {
      this.#detachSplit();
      if (this.#secondaryPane !== null) {
        this.#secondaryPane.root.remove();
        this.#secondaryPane.destroy();
        this.#secondaryPane = null;
      }
      this.#panesEl.style.removeProperty("--split-left");
    }
  }

  #detachSplit(): void {
    this.#splitAbort?.abort();
    this.#splitAbort = null;
    if (this.#gutterEl !== null) {
      this.#gutterEl.remove();
      this.#gutterEl = null;
    }
  }

  #syncGutterLabel(): void {
    if (this.#gutterEl === null) {
      return;
    }
    const label = this.#ctx.i18n.t("layout.dragToResize");
    this.#gutterEl.setAttribute("aria-label", label);
    this.#gutterEl.setAttribute("title", label);
  }
}
