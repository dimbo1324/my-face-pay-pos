import type { Page } from "@playwright/test";

export const WORKSPACE_IDS = ["overview", "logs", "pipeline", "fleet", "cli"] as const;

const STATUS = {
  enabled: true,
  log_level: { local: "all", docker: "all", local_source: "default", docker_source: "default" },
  out_directory: "out",
  categories: [{ category: "services", file_count: 1, entry_count: 2 }],
  services: [],
  active_traces_count: 0,
  error_count: 0,
  warn_count: 0,
  total_entries: 2,
  parsers: [],
};

const CAPABILITIES = {
  mode: "local",
  hostOs: "linux",
  bindAddress: "127.0.0.1:8086",
  operatorId: "e2e",
  maxCmdBytes: 4096,
  modules: {
    logs: true,
    traces: true,
    simulation: true,
    domainCli: true,
    pty: false,
    fleet: true,
    health: true,
  },
  cli: {
    wsPath: "/ws/v1/cli",
    schemaPath: "/api/v1/cli/schema",
    adminApiConfigured: false,
    defaultTenantId: null,
    allowSkipConfirm: false,
  },
  health: { prometheusConfigured: false, grafanaUrl: null, targetsCount: 0 },
};

/**
 * Answers the console's API with a minimal healthy backend: status and capabilities are
 * served, every other endpoint is unavailable (503), the CLI WebSocket is refused. The shell
 * must render and navigate regardless of what the optional endpoints return.
 */
export async function mockMinimalBackend(page: Page): Promise<void> {
  await page.routeWebSocket(/\/ws\/v1\//, (ws) => ws.close());
  await page.route(/\/api\/v1\//, async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/api/v1/status") {
      await route.fulfill({ json: STATUS });
    } else if (path === "/api/v1/capabilities") {
      await route.fulfill({ json: CAPABILITIES });
    } else {
      await route.fulfill({ status: 503, json: { error: "unavailable in e2e" } });
    }
  });
}

export async function mockOfflineBackend(page: Page): Promise<void> {
  await page.routeWebSocket(/\/ws\/v1\//, (ws) => ws.close());
  await page.route(/\/api\/v1\//, (route) => route.abort("connectionrefused"));
}
