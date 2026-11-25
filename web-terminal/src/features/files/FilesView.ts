import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import {
  escapeAttr,
  escapeHtml,
  formatBytes,
  formatShortTime,
  qs,
} from "../../core/Dom.ts";
import { LOG_CATEGORIES } from "../../domain/types.ts";
import type {
  CategoryFilter,
  DiscoveredFile,
  LogCategory,
  TerminalTabState,
} from "../../domain/types.ts";
import type { TranslationKey } from "../../i18n/TranslationDictionary.ts";
import { spriteIcon } from "../ui/icons.ts";

function isCategoryFilter(value: string): value is CategoryFilter {
  return value === "all" || LOG_CATEGORIES.includes(value as LogCategory);
}

function categoryLabelKey(category: CategoryFilter): TranslationKey {
  switch (category) {
    case "all":
      return "files.allCategories";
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

export class FilesView extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  #selectedCategory: CategoryFilter = "all";
  #searchQuery = "";
  #pillsEl: HTMLElement | null = null;
  #countEl: HTMLElement | null = null;
  #outDirEl: HTMLElement | null = null;
  #bodyEl: HTMLElement | null = null;
  #searchInput: HTMLInputElement | null = null;

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.on(this.root, "input", (event) => {
      const target = event.target;
      if (target instanceof HTMLInputElement && target.dataset["role"] === "files-search") {
        this.#searchQuery = target.value;
        this.#renderContent();
      }
    });

    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const actionEl = target?.closest<HTMLElement>("[data-action]");
      if (actionEl === null || actionEl === undefined) {
        return;
      }

      const action = actionEl.dataset["action"];
      switch (action) {
        case "set-category": {
          const raw = actionEl.dataset["category"];
          if (raw !== undefined && isCategoryFilter(raw)) {
            this.#selectedCategory = raw;
            this.#renderContent();
          }
          break;
        }
        case "open-file": {
          const filePath = actionEl.dataset["filePath"];
          if (filePath !== undefined && filePath.length > 0) {
            this.#ctx.store.openFileInTerminal(filePath);
          }
          break;
        }
        case "export-file": {
          event.stopPropagation();
          const filePath = actionEl.dataset["filePath"];
          if (filePath !== undefined && filePath.length > 0) {
            this.#exportFile(filePath);
          }
          break;
        }
        case "refresh-all":
          void this.#ctx.stream.refreshAll();
          break;
        default:
          break;
      }
    });

    const syncIfVisible = (): void => {
      if (this.#ctx.store.get("activeView") === "files") {
        this.#renderContent();
      }
    };

    this.own(this.#ctx.store.subscribe("activeView", syncIfVisible));
    this.own(this.#ctx.store.subscribe("files", syncIfVisible));
    this.own(this.#ctx.store.subscribe("outDirectory", syncIfVisible));
    this.own(
      this.#ctx.i18n.subscribe(() => {
        this.#renderShell();
        this.#renderContent();
      }),
    );

    this.#renderShell();
    this.#renderContent();
  }

  #renderShell(): void {
    const { i18n, store } = this.#ctx;
    const outDir = store.get("outDirectory");

    this.root.innerHTML = `
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${escapeHtml(i18n.t("files.title"))}</h1>
          <p class="view-header__subtitle">${escapeHtml(i18n.t("files.subtitle"))}</p>
        </div>
        <div class="view-header__actions">
          <button type="button" class="btn btn--sm" data-action="refresh-all">
            ${spriteIcon("i-refresh", "icon--sm")}
            <span>${escapeHtml(i18n.t("topbar.refresh"))}</span>
          </button>
        </div>
      </header>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow" data-role="files-outdir">${escapeHtml(outDir)}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("files.title"))}</h2>
          </div>
          <span class="badge badge--neutral" data-role="files-count"></span>
        </div>

        <div class="terminal-filters">
          <div class="flex-row flex-wrap gap-2" data-role="category-pills" role="group" aria-label="${escapeAttr(i18n.t("files.allCategories"))}"></div>
          <div class="filter-search-wrap">
            <span class="filter-search-wrap__icon">${spriteIcon("i-search", "icon--sm")}</span>
            <input
              type="search"
              class="filter-search"
              data-role="files-search"
              placeholder="${escapeAttr(i18n.t("files.searchPlaceholder"))}"
              value="${escapeAttr(this.#searchQuery)}"
              autocomplete="off"
              spellcheck="false"
            />
          </div>
        </div>

        <div class="panel__body panel__body--flush" data-role="files-body"></div>
      </section>
    `;

    this.#pillsEl = qs<HTMLElement>("[data-role='category-pills']", this.root);
    this.#countEl = qs<HTMLElement>("[data-role='files-count']", this.root);
    this.#outDirEl = qs<HTMLElement>("[data-role='files-outdir']", this.root);
    this.#bodyEl = qs<HTMLElement>("[data-role='files-body']", this.root);
    this.#searchInput = qs<HTMLInputElement>("[data-role='files-search']", this.root);
    if (this.#searchInput !== null) {
      this.#searchInput.value = this.#searchQuery;
    }
  }

  #renderContent(): void {
    const { store, i18n } = this.#ctx;
    const allFiles = store.get("files");
    const outDir = store.get("outDirectory");

    if (this.#outDirEl !== null) {
      this.#outDirEl.textContent = outDir;
    }

    const countsByCategory = new Map<CategoryFilter, number>();
    countsByCategory.set("all", allFiles.length);
    for (const cat of LOG_CATEGORIES) {
      countsByCategory.set(cat, 0);
    }
    for (const file of allFiles) {
      countsByCategory.set(file.category, (countsByCategory.get(file.category) ?? 0) + 1);
    }

    if (this.#pillsEl !== null) {
      const categories: readonly CategoryFilter[] = ["all", ...LOG_CATEGORIES];
      this.#pillsEl.innerHTML = categories
        .map((cat) => {
          const count = countsByCategory.get(cat) ?? 0;
          const isActive = this.#selectedCategory === cat;
          return `
            <button
              type="button"
              class="btn btn--sm${isActive ? " is-active" : ""}"
              data-action="set-category"
              data-category="${escapeAttr(cat)}"
              aria-pressed="${isActive ? "true" : "false"}"
            >
              <span>${escapeHtml(i18n.t(categoryLabelKey(cat)))}</span>
              <span class="tab-btn__count">${count}</span>
            </button>
          `;
        })
        .join("");
    }

    const filtered = this.#filterFiles(allFiles);

    if (this.#countEl !== null) {
      this.#countEl.textContent = i18n.t("overview.filesCount", { count: filtered.length });
    }

    if (this.#bodyEl === null) {
      return;
    }

    if (filtered.length === 0) {
      this.#bodyEl.innerHTML = `
        <div class="empty-state">
          <span class="empty-state__icon">${spriteIcon("i-folder", "icon--md")}</span>
          <p class="empty-state__text">${escapeHtml(i18n.t("settings.filesEmpty"))}</p>
        </div>
      `;
      return;
    }

    this.#bodyEl.innerHTML = `
      <div class="files-table-wrap">
        <table class="files-table">
          <thead>
            <tr>
              <th>${escapeHtml(i18n.t("settings.filePath"))}</th>
              <th>${escapeHtml(i18n.t("settings.fileCategory"))}</th>
              <th>${escapeHtml(i18n.t("settings.fileService"))}</th>
              <th>${escapeHtml(i18n.t("settings.fileLines"))}</th>
              <th>${escapeHtml(i18n.t("settings.fileSize"))}</th>
              <th>${escapeHtml(i18n.t("traces.updatedAt"))}</th>
              <th>${escapeHtml(i18n.t("settings.fileAction"))}</th>
            </tr>
          </thead>
          <tbody>
            ${filtered
              .map(
                (file) => `
                  <tr data-action="open-file" data-file-path="${escapeAttr(file.relative_path)}">
                    <td class="file-path">${escapeHtml(file.relative_path)}</td>
                    <td><span class="badge badge--info">${escapeHtml(file.category)}</span></td>
                    <td class="text-mono">${escapeHtml(file.service)}</td>
                    <td class="text-mono">${file.line_count}</td>
                    <td class="text-mono">${escapeHtml(formatBytes(file.size_bytes))}</td>
                    <td class="text-mono">${escapeHtml(formatShortTime(file.modified_at))}</td>
                    <td>
                      <div class="flex-row gap-2">
                        <button
                          type="button"
                          class="btn btn--sm btn--ghost"
                          data-action="open-file"
                          data-file-path="${escapeAttr(file.relative_path)}"
                        >
                          <span>${escapeHtml(i18n.t("settings.openFile"))}</span>
                          ${spriteIcon("i-arrow-right", "icon--sm")}
                        </button>
                        <button
                          type="button"
                          class="btn btn--sm"
                          data-action="export-file"
                          data-file-path="${escapeAttr(file.relative_path)}"
                          title="${escapeAttr(i18n.t("terminal.exportJsonl"))}"
                        >
                          ${spriteIcon("i-download", "icon--sm")}
                          <span>${escapeHtml(i18n.t("terminal.export"))}</span>
                        </button>
                      </div>
                    </td>
                  </tr>
                `,
              )
              .join("")}
          </tbody>
        </table>
      </div>
    `;
  }

  #filterFiles(files: readonly DiscoveredFile[]): readonly DiscoveredFile[] {
    const needle = this.#searchQuery.trim().toLowerCase();
    return files.filter((file) => {
      if (this.#selectedCategory !== "all" && file.category !== this.#selectedCategory) {
        return false;
      }
      if (needle.length === 0) {
        return true;
      }
      const haystack = `${file.relative_path} ${file.service} ${file.category}`.toLowerCase();
      return haystack.includes(needle);
    });
  }

  #exportFile(filePath: string): void {
    const syntheticTab: TerminalTabState = {
      id: "file-export",
      title: filePath,
      category: "all",
      service: "",
      level: "ALL",
      search: "",
      requestId: "",
      file: filePath,
      paused: false,
      autoScroll: false,
      bookmarksOnly: false,
      bufferedCount: 0,
    };

    const safeName = filePath.replace(/[^a-zA-Z0-9._-]+/g, "_");
    const url = this.#ctx.api.buildExportUrl("jsonl", syntheticTab);
    const link = document.createElement("a");
    link.href = url;
    link.download = `${safeName}.jsonl`;
    link.rel = "noopener noreferrer";
    document.body.appendChild(link);
    link.click();
    link.remove();
  }
}
