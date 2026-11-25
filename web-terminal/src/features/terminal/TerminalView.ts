import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { qs } from "../../core/Dom.ts";
import { LogPane } from "./LogPane.ts";
import { TerminalTabBar } from "./TerminalTabBar.ts";

export class TerminalView extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  #tabBar: TerminalTabBar | null = null;
  #panesEl: HTMLElement | null = null;
  #primaryPane: LogPane | null = null;
  #secondaryPane: LogPane | null = null;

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

    this.#syncPanes();
  }

  protected override onDestroy(): void {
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

    if (this.#primaryPane === null) {
      const primaryRoot = document.createElement("div");
      this.#panesEl.appendChild(primaryRoot);
      this.#primaryPane = new LogPane(primaryRoot, this.#ctx, activeTab.id, true).mount();
    } else {
      this.#primaryPane.setBinding(activeTab.id, true);
    }

    if (isActuallySplit && secondaryTab !== null) {
      if (this.#secondaryPane === null) {
        const secondaryRoot = document.createElement("div");
        this.#panesEl.appendChild(secondaryRoot);
        this.#secondaryPane = new LogPane(secondaryRoot, this.#ctx, secondaryTab.id, false).mount();
      } else {
        this.#secondaryPane.setBinding(secondaryTab.id, false);
      }
    } else if (this.#secondaryPane !== null) {
      this.#secondaryPane.root.remove();
      this.#secondaryPane.destroy();
      this.#secondaryPane = null;
    }
  }
}
