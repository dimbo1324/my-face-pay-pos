import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml } from "../../core/Dom.ts";
import { spriteIcon } from "../ui/icons.ts";

export class TerminalTabBar extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const actionEl = target?.closest<HTMLElement>("[data-action]");
      if (actionEl === null || actionEl === undefined) {
        return;
      }

      const action = actionEl.dataset["action"];
      switch (action) {
        case "activate-tab": {
          const tabId = actionEl.dataset["tabId"];
          if (tabId !== undefined) {
            this.#ctx.store.activateTab(tabId);
          }
          break;
        }
        case "close-tab": {
          event.stopPropagation();
          const tabId = actionEl.dataset["tabId"];
          if (tabId !== undefined) {
            this.#ctx.store.closeTab(tabId);
          }
          break;
        }
        case "add-tab": {
          const nextNum = this.#ctx.store.get("tabs").length + 1;
          this.#ctx.store.addTab({
            title: this.#ctx.i18n.t("terminal.defaultTabTitle", { num: nextNum }),
          });
          break;
        }
        case "toggle-split":
          this.#ctx.store.toggleSplitView();
          break;
        default:
          break;
      }
    });

    this.own(this.#ctx.store.subscribe("tabs", () => this.#render()));
    this.own(this.#ctx.store.subscribe("activeTabId", () => this.#render()));
    this.own(this.#ctx.store.subscribe("secondaryTabId", () => this.#render()));
    this.own(this.#ctx.store.subscribe("splitView", () => this.#render()));
    this.own(this.#ctx.i18n.subscribe(() => this.#render()));

    this.#render();
  }

  #render(): void {
    const { store, i18n } = this.#ctx;
    const tabs = store.get("tabs");
    const activeId = store.get("activeTabId");
    const secondaryId = store.get("secondaryTabId");
    const splitView = store.get("splitView");
    const canClose = tabs.length > 1;

    const tabsHtml = tabs
      .map((tab) => {
        const isActive = tab.id === activeId;
        const isSecondary = splitView && tab.id === secondaryId;
        const activeClass = isActive ? " is-active" : "";
        const label =
          tab.service.length > 0
            ? `${tab.title} · ${tab.service}`
            : tab.requestId.length > 0
              ? `${tab.title} · ${tab.requestId.slice(0, 10)}`
              : tab.title;

        const bufferedPill =
          tab.bufferedCount > 0
            ? `<span class="tab-btn__count" title="${escapeAttr(i18n.t("terminal.bufferedNotice", { count: tab.bufferedCount }))}">+${tab.bufferedCount}</span>`
            : isSecondary
              ? `<span class="tab-btn__count">2</span>`
              : "";

        const closeBtn = canClose
          ? `<span class="tab-btn__close" role="button" tabindex="0" data-action="close-tab" data-tab-id="${escapeAttr(tab.id)}" aria-label="${escapeAttr(i18n.t("terminal.closeTab"))}">${spriteIcon("i-x", "icon--sm")}</span>`
          : "";

        return `
          <button
            type="button"
            class="tab-btn${activeClass}"
            data-action="activate-tab"
            data-tab-id="${escapeAttr(tab.id)}"
            aria-selected="${isActive ? "true" : "false"}"
          >
            <span>${escapeHtml(label)}</span>
            ${bufferedPill}
            ${closeBtn}
          </button>
        `;
      })
      .join("");

    const splitLabel = splitView ? i18n.t("terminal.singleView") : i18n.t("terminal.splitView");

    this.root.innerHTML = `
      <div class="tab-strip" role="tablist">
        ${tabsHtml}
        <button
          type="button"
          class="btn btn--sm btn--ghost"
          data-action="add-tab"
          title="${escapeAttr(i18n.t("terminal.newTab"))}"
        >
          ${spriteIcon("i-plus", "icon--sm")}
          <span>${escapeHtml(i18n.t("terminal.newTab"))}</span>
        </button>
      </div>

      <div class="terminal-tabs__actions">
        <button
          type="button"
          class="btn btn--sm${splitView ? " is-active" : ""}"
          data-action="toggle-split"
          aria-pressed="${splitView ? "true" : "false"}"
        >
          ${spriteIcon("i-columns", "icon--sm")}
          <span>${escapeHtml(splitLabel)}</span>
        </button>
      </div>
    `;
  }
}
