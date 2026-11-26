import type { EventBus } from "../core/EventBus.ts";
import type { SafeStorage } from "../core/SafeStorage.ts";
import type { SimulationScenario } from "../domain/types.ts";
import type { I18nService } from "../i18n/I18nService.ts";
import type { ApiClient } from "../services/ApiClient.ts";
import type { LayoutPreferences } from "../services/LayoutPreferences.ts";
import type { StreamService } from "../services/StreamService.ts";
import type { TerminalStore } from "../services/TerminalStore.ts";
import type { ThemeService } from "../services/ThemeService.ts";
import type { ToastService } from "../features/ui/ToastService.ts";
import type { ViewRouter } from "./ViewRouter.ts";

export interface AppEventMap extends Record<string, unknown> {
  readonly "pipeline:animate": { readonly requestId: string | null };
  readonly "simulation:triggered": {
    readonly scenario: SimulationScenario;
    readonly requestId: string;
  };
  readonly "simulation:cleared": undefined;
}

export type Disposable = (() => void) | { destroy(): void };

export interface AppContext {
  readonly storage: SafeStorage;
  readonly theme: ThemeService;
  readonly i18n: I18nService;
  readonly layout: LayoutPreferences;
  readonly api: ApiClient;
  readonly store: TerminalStore;
  readonly stream: StreamService;
  readonly toast: ToastService;
  readonly bus: EventBus<AppEventMap>;
  readonly router: ViewRouter;
  readonly signal: AbortSignal;
  use<T extends Disposable>(disposable: T): T;
  dispose(): void;
}
