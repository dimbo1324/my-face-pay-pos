import { EventBus } from "../core/EventBus.ts";
import { SafeStorage } from "../core/SafeStorage.ts";
import { I18nService } from "../i18n/I18nService.ts";
import { ApiClient } from "../services/ApiClient.ts";
import { LayoutPreferences } from "../services/LayoutPreferences.ts";
import { StreamService } from "../services/StreamService.ts";
import { TerminalStore } from "../services/TerminalStore.ts";
import { ThemeService } from "../services/ThemeService.ts";
import { ToastService } from "../features/ui/ToastService.ts";
import type { AppContext, AppEventMap, Disposable } from "./AppContext.ts";
import { ViewRouter } from "./ViewRouter.ts";

export function createServices(baseUrl = ""): AppContext {
  const storage = new SafeStorage();
  const theme = new ThemeService(storage, "dark");
  const i18n = new I18nService(storage);
  const layout = new LayoutPreferences(storage);
  const api = new ApiClient(baseUrl);
  const store = new TerminalStore();
  const toast = new ToastService();
  const bus = new EventBus<AppEventMap>();
  const router = new ViewRouter(store);

  const abortController = new AbortController();
  const disposables: Disposable[] = [];
  let hasShownOfflineToast = false;

  const stream = new StreamService(api, store, {
    onConnectionChange: (next) => {
      if (next === "live" && hasShownOfflineToast) {
        hasShownOfflineToast = false;
        toast.show(i18n.t("toast.streamReconnected"), "ok");
      } else if (next === "offline" && !hasShownOfflineToast) {
        hasShownOfflineToast = true;
        toast.show(i18n.t("toast.streamFallbackPolling"), "warn");
      }
    },
    onCleared: () => {
      bus.emit("simulation:cleared", undefined);
    },
  });

  const use = <T extends Disposable>(disposable: T): T => {
    disposables.push(disposable);
    return disposable;
  };

  const dispose = (): void => {
    abortController.abort();
    stream.stop();
    router.destroy();
    bus.clear();
    toast.clear();

    for (let index = disposables.length - 1; index >= 0; index -= 1) {
      const item = disposables[index];
      if (item === undefined) {
        continue;
      }
      if (typeof item === "function") {
        item();
      } else {
        item.destroy();
      }
    }

    disposables.length = 0;
  };

  return {
    storage,
    theme,
    i18n,
    layout,
    api,
    store,
    stream,
    toast,
    bus,
    router,
    signal: abortController.signal,
    use,
    dispose,
  };
}
