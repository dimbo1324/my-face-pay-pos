import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml, qs } from "../../core/Dom.ts";
import { LogFilterEngine } from "../../domain/logFilter.ts";
import { PIPELINE_NODES } from "../../domain/pipelineModel.ts";
import { LOG_CATEGORIES, SEVERITY_LEVELS } from "../../domain/types.ts";
import type {
  CategoryFilter,
  ExportFormat,
  LogCategory,
  LogEntry,
  SeverityFilter,
  TerminalTabState,
} from "../../domain/types.ts";
import type { TranslationKey } from "../../i18n/TranslationDictionary.ts";
import { renderLogRowHtml, spriteIcon } from "../ui/icons.ts";

const MAX_RENDERED_ROWS = 500;

function categoryTranslationKey(category: CategoryFilter): TranslationKey {
  switch (category) {
    case "all":
      return "category.all";
    case "services":
      return "category.services";
    case "docker":
      return "category.docker";
    case "android":
      return "category.android";
    case "xtask":
      return "category.xtask";
    case "stand":
      return "category.stand";
    case "tests":
      return "category.tests";
    case "reports":
      return "category.reports";
  }
}

function isExportFormat(value: string): value is ExportFormat {
  return value === "jsonl" || value === "json" || value === "csv" || value === "log";
}

function isCategoryFilter(value: string): value is CategoryFilter {
  return value === "all" || LOG_CATEGORIES.includes(value as LogCategory);
}

function isSeverityFilter(value: string): value is SeverityFilter {
  return value === "ALL" || (SEVERITY_LEVELS as readonly string[]).includes(value);
}

export class LogPane extends Component<HTMLElement> {
  readonly #ctx: AppContext;
  #tabId: string;
  #focused: boolean;
  #pausedSnapshot: readonly LogEntry[] | null = null;
  #knownServiceSignature = "";

  #titleEl: HTMLElement | null = null;
  #countEl: HTMLElement | null = null;
  #bufferedEl: HTMLElement | null = null;
  #categorySelect: HTMLSelectElement | null = null;
  #serviceSelect: HTMLSelectElement | null = null;
  #levelSelect: HTMLSelectElement | null = null;
  #searchInput: HTMLInputElement | null = null;
  #chipsEl: HTMLElement | null = null;
  #pauseBtn: HTMLButtonElement | null = null;
  #autoScrollBtn: HTMLButtonElement | null = null;
  #bookmarksBtn: HTMLButtonElement | null = null;
  #exportSelect: HTMLSelectElement | null = null;
  #streamEl: HTMLElement | null = null;

  public constructor(root: HTMLElement, ctx: AppContext, tabId: string, focused: boolean) {
    super(root);
    this.#ctx = ctx;
    this.#tabId = tabId;
    this.#focused = focused;
  }

  public setBinding(tabId: string, focused: boolean): void {
    const tabChanged = this.#tabId !== tabId;
    this.#tabId = tabId;
    this.#focused = focused;
    this.root.classList.toggle("is-focused", focused);

    if (tabChanged) {
      this.#pausedSnapshot = null;
      this.#syncAll(true);
    }
  }

  protected override onMount(): void {
    this.root.className = `terminal-pane${this.#focused ? " is-focused" : ""}`;

    this.on(this.root, "input", (event) => {
      const target = event.target;
      if (target instanceof HTMLInputElement && target.dataset["role"] === "search-input") {
        this.#ctx.store.updateTab(this.#tabId, { search: target.value });
        this.#renderStreamOnly();
      }
    });

    this.on(this.root, "change", (event) => {
      const target = event.target;
      if (!(target instanceof HTMLSelectElement)) {
        return;
      }

      const role = target.dataset["role"];
      if (role === "category-select" && isCategoryFilter(target.value)) {
        this.#ctx.store.updateTab(this.#tabId, { category: target.value });
      } else if (role === "service-select") {
        this.#ctx.store.updateTab(this.#tabId, { service: target.value });
      } else if (role === "level-select" && isSeverityFilter(target.value)) {
        this.#ctx.store.updateTab(this.#tabId, { level: target.value });
      } else if (role === "export-select") {
        const format = target.value;
        target.value = "";
        if (isExportFormat(format)) {
          this.#triggerExport(format);
        }
      }
    });

    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const actionEl = target?.closest<HTMLElement>("[data-action]");
      if (actionEl === null || actionEl === undefined) {
        return;
      }

      const action = actionEl.dataset["action"];
      const tab = this.#getTab();
      if (tab === null) {
        return;
      }

      switch (action) {
        case "toggle-pause": {
          const nextPaused = !tab.paused;
          if (nextPaused) {
            this.#pausedSnapshot = this.#ctx.store.get("entries");
          } else {
            this.#pausedSnapshot = null;
          }
          this.#ctx.store.updateTab(this.#tabId, { paused: nextPaused });
          break;
        }
        case "toggle-autoscroll":
          this.#ctx.store.updateTab(this.#tabId, { autoScroll: !tab.autoScroll });
          break;
        case "toggle-bookmarks":
          this.#ctx.store.updateTab(this.#tabId, { bookmarksOnly: !tab.bookmarksOnly });
          break;
        case "clear-req":
          this.#ctx.store.updateTab(this.#tabId, { requestId: "" });
          break;
        case "clear-file":
          this.#ctx.store.updateTab(this.#tabId, { file: "" });
          break;
        case "reset-filters":
          this.#ctx.store.updateTab(this.#tabId, {
            category: "all",
            service: "",
            level: "ALL",
            search: "",
            requestId: "",
            file: "",
            bookmarksOnly: false,
          });
          break;
        case "toggle-bookmark": {
          event.stopPropagation();
          const rawId = actionEl.dataset["logId"];
          const id = rawId !== undefined ? Number(rawId) : Number.NaN;
          if (Number.isFinite(id)) {
            this.#ctx.store.toggleBookmark(id);
          }
          break;
        }
        case "open-trace": {
          event.stopPropagation();
          const reqId = actionEl.dataset["requestId"];
          if (reqId !== undefined && reqId.length > 0) {
            this.#ctx.store.openTrace(reqId);
          }
          break;
        }
        case "inspect-log": {
          const rawId = actionEl.dataset["logId"];
          const id = rawId !== undefined ? Number(rawId) : Number.NaN;
          if (Number.isFinite(id)) {
            this.#ctx.store.openLogInspector(id);
          }
          break;
        }
        default:
          break;
      }
    });

    this.own(
      this.#ctx.store.subscribe("entries", () => {
        if (this.#ctx.store.get("activeView") === "terminal") {
          this.#renderStreamOnly();
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("tabs", () => {
        if (this.#ctx.store.get("activeView") === "terminal") {
          this.#syncAll(false);
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("bookmarks", () => {
        if (this.#ctx.store.get("activeView") === "terminal") {
          this.#renderStreamOnly();
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("selectedLogId", () => {
        if (this.#ctx.store.get("activeView") === "terminal") {
          this.#renderStreamOnly();
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("services", () => {
        this.#populateServiceOptions();
      }),
    );

    this.own(
      this.#ctx.store.subscribe("activeView", (view) => {
        if (view === "terminal") {
          this.#syncAll(false);
        }
      }),
    );

    this.own(
      this.#ctx.i18n.subscribe(() => {
        this.#buildShell();
        this.#syncAll(true);
      }),
    );

    this.#buildShell();
    this.#syncAll(true);
  }

  #getTab(): TerminalTabState | null {
    return this.#ctx.store.getTab(this.#tabId);
  }

  #buildShell(): void {
    const { i18n } = this.#ctx;

    const categoryOptions = [
      `<option value="all">${escapeHtml(i18n.t("terminal.allCategories"))}</option>`,
      ...LOG_CATEGORIES.map(
        (cat) =>
          `<option value="${escapeAttr(cat)}">${escapeHtml(i18n.t(categoryTranslationKey(cat)))}</option>`,
      ),
    ].join("");

    const levelOptions = [
      `<option value="ALL">${escapeHtml(i18n.t("terminal.allLevels"))}</option>`,
      `<option value="ERROR">ERROR</option>`,
      `<option value="WARN">WARN+</option>`,
      `<option value="INFO">INFO+</option>`,
      `<option value="DEBUG">DEBUG+</option>`,
      `<option value="TRACE">TRACE+</option>`,
    ].join("");

    this.root.innerHTML = `
      <div class="terminal-pane__head">
        <div class="terminal-pane__title">
          ${spriteIcon("i-terminal", "icon--sm")}
          <span data-role="pane-title"></span>
          <span class="badge badge--neutral" data-role="pane-count"></span>
          <span class="badge badge--warn is-hidden" data-role="pane-buffered"></span>
        </div>

        <div class="flex-row flex-wrap gap-2">
          <button type="button" class="btn btn--sm" data-action="toggle-pause" data-role="btn-pause"></button>
          <button type="button" class="btn btn--sm" data-action="toggle-autoscroll" data-role="btn-autoscroll">
            <span>${escapeHtml(i18n.t("terminal.autoScroll"))}</span>
          </button>
          <button type="button" class="btn btn--sm" data-action="toggle-bookmarks" data-role="btn-bookmarks">
            ${spriteIcon("i-star", "icon--sm")}
            <span>${escapeHtml(i18n.t("terminal.bookmarksOnly"))}</span>
          </button>
          <select class="filter-select" data-role="export-select" aria-label="${escapeAttr(i18n.t("terminal.export"))}">
            <option value="">${escapeHtml(i18n.t("terminal.export"))}…</option>
            <option value="jsonl">${escapeHtml(i18n.t("terminal.exportJsonl"))}</option>
            <option value="json">${escapeHtml(i18n.t("terminal.exportJson"))}</option>
            <option value="csv">${escapeHtml(i18n.t("terminal.exportCsv"))}</option>
            <option value="log">${escapeHtml(i18n.t("terminal.exportLog"))}</option>
          </select>
        </div>
      </div>

      <div class="terminal-filters">
        <select class="filter-select" data-role="category-select" aria-label="${escapeAttr(i18n.t("terminal.allCategories"))}">
          ${categoryOptions}
        </select>

        <select class="filter-select" data-role="service-select" aria-label="${escapeAttr(i18n.t("terminal.allServices"))}"></select>

        <select class="filter-select" data-role="level-select" aria-label="${escapeAttr(i18n.t("terminal.allLevels"))}">
          ${levelOptions}
        </select>

        <div class="filter-search-wrap">
          <span class="filter-search-wrap__icon">${spriteIcon("i-search", "icon--sm")}</span>
          <input
            type="search"
            class="filter-search"
            data-role="search-input"
            placeholder="${escapeAttr(i18n.t("terminal.searchPlaceholder"))}"
            autocomplete="off"
            spellcheck="false"
          />
        </div>

        <div class="flex-row flex-wrap gap-2" data-role="active-chips"></div>
      </div>

      <div class="log-stream" data-role="log-stream" role="list"></div>
    `;

    this.#titleEl = qs<HTMLElement>("[data-role='pane-title']", this.root);
    this.#countEl = qs<HTMLElement>("[data-role='pane-count']", this.root);
    this.#bufferedEl = qs<HTMLElement>("[data-role='pane-buffered']", this.root);
    this.#categorySelect = qs<HTMLSelectElement>("[data-role='category-select']", this.root);
    this.#serviceSelect = qs<HTMLSelectElement>("[data-role='service-select']", this.root);
    this.#levelSelect = qs<HTMLSelectElement>("[data-role='level-select']", this.root);
    this.#searchInput = qs<HTMLInputElement>("[data-role='search-input']", this.root);
    this.#chipsEl = qs<HTMLElement>("[data-role='active-chips']", this.root);
    this.#pauseBtn = qs<HTMLButtonElement>("[data-role='btn-pause']", this.root);
    this.#autoScrollBtn = qs<HTMLButtonElement>("[data-role='btn-autoscroll']", this.root);
    this.#bookmarksBtn = qs<HTMLButtonElement>("[data-role='btn-bookmarks']", this.root);
    this.#exportSelect = qs<HTMLSelectElement>("[data-role='export-select']", this.root);
    this.#streamEl = qs<HTMLElement>("[data-role='log-stream']", this.root);

    this.#knownServiceSignature = "";
    this.#populateServiceOptions();
  }

  #populateServiceOptions(): void {
    if (this.#serviceSelect === null) {
      return;
    }

    const serviceSet = new Set<string>();
    for (const node of PIPELINE_NODES) {
      serviceSet.add(node.filterService);
    }
    for (const svc of this.#ctx.store.get("services")) {
      if (svc.service.trim().length > 0) {
        serviceSet.add(svc.service.trim());
      }
    }

    const tab = this.#getTab();
    if (tab !== null && tab.service.trim().length > 0) {
      serviceSet.add(tab.service.trim());
    }

    const sorted = Array.from(serviceSet).sort((a, b) => a.localeCompare(b));
    const signature = `${this.#ctx.i18n.locale}:${sorted.join("|")}`;
    if (signature === this.#knownServiceSignature) {
      return;
    }

    this.#knownServiceSignature = signature;
    const currentValue = tab?.service ?? "";

    this.#serviceSelect.innerHTML = [
      `<option value="">${escapeHtml(this.#ctx.i18n.t("terminal.allServices"))}</option>`,
      ...sorted.map(
        (svc) => `<option value="${escapeAttr(svc)}">${escapeHtml(svc)}</option>`,
      ),
    ].join("");
    this.#serviceSelect.value = currentValue;
  }

  #syncAll(forceSearchValue: boolean): void {
    const tab = this.#getTab();
    if (tab === null) {
      return;
    }

    if (!tab.paused) {
      this.#pausedSnapshot = null;
    }

    this.#populateServiceOptions();
    this.#syncToolbar(tab, forceSearchValue);
    this.#renderStreamOnly();
  }

  #syncToolbar(tab: TerminalTabState, forceSearchValue: boolean): void {
    const { i18n } = this.#ctx;

    if (this.#titleEl !== null) {
      this.#titleEl.textContent = tab.title;
    }

    if (this.#bufferedEl !== null) {
      if (tab.paused && tab.bufferedCount > 0) {
        this.#bufferedEl.textContent = i18n.t("terminal.bufferedNotice", {
          count: tab.bufferedCount,
        });
        this.#bufferedEl.classList.remove("is-hidden");
      } else {
        this.#bufferedEl.classList.add("is-hidden");
      }
    }

    if (this.#categorySelect !== null && this.#categorySelect.value !== tab.category) {
      this.#categorySelect.value = tab.category;
    }
    if (this.#serviceSelect !== null && this.#serviceSelect.value !== tab.service) {
      this.#serviceSelect.value = tab.service;
    }
    if (this.#levelSelect !== null && this.#levelSelect.value !== tab.level) {
      this.#levelSelect.value = tab.level;
    }

    if (
      this.#searchInput !== null &&
      (forceSearchValue || document.activeElement !== this.#searchInput)
    ) {
      this.#searchInput.value = tab.search;
    }

    if (this.#pauseBtn !== null) {
      this.#pauseBtn.classList.toggle("is-active", tab.paused);
      this.#pauseBtn.innerHTML = `${spriteIcon(tab.paused ? "i-play" : "i-pause", "icon--sm")}<span>${escapeHtml(i18n.t(tab.paused ? "terminal.resume" : "terminal.pause"))}</span>`;
    }

    if (this.#autoScrollBtn !== null) {
      this.#autoScrollBtn.classList.toggle("is-active", tab.autoScroll);
    }

    if (this.#bookmarksBtn !== null) {
      this.#bookmarksBtn.classList.toggle("is-active", tab.bookmarksOnly);
    }

    if (this.#exportSelect !== null && this.#exportSelect.value !== "") {
      this.#exportSelect.value = "";
    }

    if (this.#chipsEl !== null) {
      const chips: string[] = [];

      if (tab.requestId.trim().length > 0) {
        chips.push(`
          <button type="button" class="btn btn--sm is-active" data-action="clear-req">
            <span>req: ${escapeHtml(tab.requestId)}</span>
            ${spriteIcon("i-x", "icon--sm")}
          </button>
        `);
      }

      if (tab.file.trim().length > 0) {
        chips.push(`
          <button type="button" class="btn btn--sm is-active" data-action="clear-file">
            <span>${escapeHtml(i18n.t("terminal.fileFilterActive", { file: tab.file }))}</span>
            ${spriteIcon("i-x", "icon--sm")}
          </button>
        `);
      }

      const hasAnyFilter =
        tab.category !== "all" ||
        tab.service.length > 0 ||
        tab.level !== "ALL" ||
        tab.search.length > 0 ||
        tab.requestId.length > 0 ||
        tab.file.length > 0 ||
        tab.bookmarksOnly;

      if (hasAnyFilter) {
        chips.push(`
          <button type="button" class="btn btn--sm btn--ghost" data-action="reset-filters">
            <span>${escapeHtml(i18n.t("terminal.clearFilters"))}</span>
          </button>
        `);
      }

      this.#chipsEl.innerHTML = chips.join("");
    }
  }

  #renderStreamOnly(): void {
    const tab = this.#getTab();
    if (tab === null || this.#streamEl === null) {
      return;
    }

    const { store, i18n } = this.#ctx;
    const sourceEntries = tab.paused && this.#pausedSnapshot !== null
      ? this.#pausedSnapshot
      : store.get("entries");

    const bookmarks = store.get("bookmarks");
    const selectedLogId = store.get("selectedLogId");
    const matched = LogFilterEngine.filter(sourceEntries, tab, bookmarks);
    const visible =
      matched.length > MAX_RENDERED_ROWS
        ? matched.slice(matched.length - MAX_RENDERED_ROWS)
        : matched;

    if (this.#countEl !== null) {
      this.#countEl.textContent = i18n.t("terminal.showingCount", {
        shown: visible.length,
        total: sourceEntries.length,
      });
    }

    if (visible.length === 0) {
      this.#streamEl.innerHTML = `
        <div class="empty-state">
          <span class="empty-state__icon">${spriteIcon("i-terminal", "icon--md")}</span>
          <p class="empty-state__title">${escapeHtml(i18n.t("terminal.emptyTitle"))}</p>
          <p class="empty-state__text">${escapeHtml(i18n.t("terminal.emptyHint"))}</p>
        </div>
      `;
      return;
    }

    const rowsHtml = visible
      .map((entry) =>
        renderLogRowHtml(entry, {
          selected: entry.id === selectedLogId,
          bookmarked: bookmarks.has(entry.id),
          i18n,
          searchHighlight: tab.search,
        }),
      )
      .join("");

    this.#streamEl.innerHTML = rowsHtml;

    if (tab.autoScroll && !tab.paused) {
      this.#streamEl.scrollTop = this.#streamEl.scrollHeight;
    }
  }

  #triggerExport(format: ExportFormat): void {
    const tab = this.#getTab();
    if (tab === null) {
      return;
    }

    const url = this.#ctx.api.buildExportUrl(format, tab);
    const link = document.createElement("a");
    link.href = url;
    link.download = `facepay-logs.${format}`;
    link.rel = "noopener noreferrer";
    document.body.appendChild(link);
    link.click();
    link.remove();
  }
}
