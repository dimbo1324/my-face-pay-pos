import { Component } from "../core/Component.ts";
import { qsa } from "../core/Dom.ts";
import { I18nService } from "./I18nService.ts";

export class DomTranslator extends Component<HTMLElement> {
  readonly #i18n: I18nService;

  public constructor(root: HTMLElement, i18n: I18nService) {
    super(root);
    this.#i18n = i18n;
  }

  protected override onMount(): void {
    this.own(
      this.#i18n.subscribe(() => {
        this.translate();
      }),
    );

    this.translate();
  }

  public translate(scope: ParentNode = this.root): void {
    for (const element of qsa<HTMLElement>("[data-i18n]", scope)) {
      const key = element.dataset["i18n"];
      if (key !== undefined && I18nService.isTranslationKey(key)) {
        element.textContent = this.#i18n.t(key);
      }
    }

    for (const element of qsa<HTMLElement>("[data-i18n-placeholder]", scope)) {
      const key = element.dataset["i18nPlaceholder"];
      if (key !== undefined && I18nService.isTranslationKey(key)) {
        element.setAttribute("placeholder", this.#i18n.t(key));
      }
    }

    for (const element of qsa<HTMLElement>("[data-i18n-title]", scope)) {
      const key = element.dataset["i18nTitle"];
      if (key !== undefined && I18nService.isTranslationKey(key)) {
        const translated = this.#i18n.t(key);
        element.setAttribute("title", translated);
        if (!element.hasAttribute("data-i18n-aria-label")) {
          element.setAttribute("aria-label", translated);
        }
      }
    }

    for (const element of qsa<HTMLElement>("[data-i18n-aria-label]", scope)) {
      const key = element.dataset["i18nAriaLabel"];
      if (key !== undefined && I18nService.isTranslationKey(key)) {
        element.setAttribute("aria-label", this.#i18n.t(key));
      }
    }
  }
}
