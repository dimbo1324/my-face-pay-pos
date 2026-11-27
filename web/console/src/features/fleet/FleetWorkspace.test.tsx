import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { consoleApi } from "@/api/client";
import type { FleetTerminalEntry, FleetTerminalsResponse } from "@/api/types";
import { logEntry } from "@/features/overview/fixtures";
import { SLIDE_CLI, useConsoleStore } from "@/store/useConsoleStore";
import { FleetWorkspace } from "./FleetWorkspace";

vi.mock("@/api/client", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/api/client")>();
  return {
    ...actual,
    consoleApi: {
      getFleetTerminals: vi.fn(),
    },
  };
});

const TENANT = "11111111-2222-4333-8444-555555555555";
const initial = useConsoleStore.getState();

function terminal(
  id: string,
  name: string,
  overrides: Partial<FleetTerminalEntry> = {},
): FleetTerminalEntry {
  return {
    id,
    tenantId: TENANT,
    name,
    certificateFingerprint: `${id.slice(0, 2)}`.repeat(32),
    status: "active",
    canEnroll: true,
    createdAt: "2026-11-01T10:00:00Z",
    source: "admin_api",
    lastSeenAt: "2026-11-26T21:00:00Z",
    requestsCount: 10,
    errorCount: 0,
    avgLatencyMs: 120,
    ...overrides,
  };
}

const FRONT = terminal("aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee", "Front Desk");
const BACK = terminal("bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee", "Back Office", {
  status: "blocked",
  certificateFingerprint: "cafe".repeat(16),
});
const OLD = terminal("cccccccc-bbbb-4ccc-8ddd-eeeeeeeeeeee", "Old Till", { status: "revoked" });

function registry(overrides: Partial<FleetTerminalsResponse> = {}): FleetTerminalsResponse {
  return {
    adminApiConfigured: true,
    tenantId: TENANT,
    error: null,
    terminals: [FRONT, BACK, OLD],
    ...overrides,
  };
}

function table(): HTMLElement {
  return screen.getByRole("table", { name: "POS terminals" });
}

function inspector(): HTMLElement {
  return screen.getByRole("region", { name: /^Inspect terminal: / });
}

beforeEach(() => {
  vi.mocked(consoleApi.getFleetTerminals).mockReset();
  useConsoleStore.setState({
    ...initial,
    locale: "en",
    fleetTerminals: null,
    capabilities: null,
    entries: [],
    pendingCliCommand: null,
    activeSlide: 0,
  });
});

describe("FleetWorkspace", () => {
  it("shows an explicit empty state and the inferred-data banner without a registry", () => {
    useConsoleStore.setState({
      fleetTerminals: { adminApiConfigured: false, tenantId: null, error: null, terminals: [] },
    });
    render(<FleetWorkspace />);

    expect(screen.getByText("No terminals yet")).toBeInTheDocument();
    expect(screen.getByRole("note")).toHaveTextContent("Admin API is not configured");
    expect(screen.getByText("Select a terminal to inspect it.")).toBeInTheDocument();
  });

  it("infers terminals from logs and keeps every action disabled", () => {
    useConsoleStore.setState({
      fleetTerminals: { adminApiConfigured: false, tenantId: null, error: null, terminals: [] },
      entries: [
        logEntry({ fields: { terminal_id: FRONT.id, battery_pct: "81" }, duration_ms: 90 }),
      ],
    });
    render(<FleetWorkspace />);

    expect(within(table()).getByText("logs")).toBeInTheDocument();
    const panel = inspector();
    expect(within(panel).getByText("81%")).toBeInTheDocument();
    for (const name of [/Inspect in CLI/, /Block…/, /Unblock…/, /Revoke…/]) {
      expect(within(panel).getByRole("button", { name })).toBeDisabled();
    }
  });

  it("lists registry terminals, filters by status and searches", () => {
    useConsoleStore.setState({ fleetTerminals: registry() });
    render(<FleetWorkspace />);

    expect(within(table()).getAllByRole("row")).toHaveLength(4);
    expect(screen.queryByRole("note")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Blocked" }));
    expect(within(table()).getByText("Back Office")).toBeInTheDocument();
    expect(within(table()).queryByText("Front Desk")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "All" }));
    fireEvent.change(screen.getByRole("searchbox", { name: "Search terminals" }), {
      target: { value: "CAFE" },
    });
    expect(within(table()).getAllByRole("row")).toHaveLength(2);
    expect(within(table()).getByText("Back Office")).toBeInTheDocument();

    fireEvent.change(screen.getByRole("searchbox", { name: "Search terminals" }), {
      target: { value: "nothing-matches" },
    });
    expect(screen.getByText("No terminals match the current filters.")).toBeInTheDocument();
  });

  it("selects a row with the keyboard and shows its details", () => {
    useConsoleStore.setState({ fleetTerminals: registry() });
    render(<FleetWorkspace />);

    expect(inspector()).toHaveAccessibleName("Inspect terminal: Front Desk");
    const backRow = within(table()).getByText("Back Office").closest("tr");
    if (!backRow) throw new Error("row missing");
    fireEvent.keyDown(backRow, { key: "Enter" });

    const panel = inspector();
    expect(panel).toHaveAccessibleName("Inspect terminal: Back Office");
    expect(within(panel).getByText("cafe".repeat(16))).toBeInTheDocument();
    expect(
      within(panel).getByText("This terminal has not reported telemetry."),
    ).toBeInTheDocument();
    expect(backRow).toHaveAttribute("aria-selected", "true");
  });

  it("routes a mutation to the Domain CLI as a dry run awaiting a reason", () => {
    useConsoleStore.setState({ fleetTerminals: registry() });
    render(<FleetWorkspace />);

    const panel = inspector();
    expect(within(panel).getByRole("button", { name: /Unblock…/ })).toBeDisabled();
    fireEvent.click(within(panel).getByRole("button", { name: /Revoke… \(irreversible\)/ }));

    const state = useConsoleStore.getState();
    expect(state.activeSlide).toBe(SLIDE_CLI);
    expect(state.pendingCliCommand).toBe(
      `terminals revoke ${FRONT.id} --tenant ${TENANT} --dry-run --reason `,
    );
    expect(consoleApi.getFleetTerminals).not.toHaveBeenCalled();
  });

  it("shows the registry error reported by the backend", () => {
    useConsoleStore.setState({
      fleetTerminals: registry({ terminals: [], error: "admin API returned 502" }),
    });
    render(<FleetWorkspace />);

    expect(screen.getByRole("alert")).toHaveTextContent(
      "Terminal registry request failed: admin API returned 502",
    );
  });

  it("refreshes with the tenant filter and surfaces a failed request", async () => {
    vi.mocked(consoleApi.getFleetTerminals).mockRejectedValueOnce(new Error("503: unavailable"));
    useConsoleStore.setState({ fleetTerminals: registry() });
    render(<FleetWorkspace />);

    fireEvent.change(screen.getByPlaceholderText("Tenant UUID"), { target: { value: TENANT } });
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));

    expect(consoleApi.getFleetTerminals).toHaveBeenCalledWith(TENANT);
    expect(await screen.findByRole("alert")).toHaveTextContent("503: unavailable");
    expect(within(table()).getByText("Front Desk")).toBeInTheDocument();
  });

  it("replaces the list after a successful refresh and clears the error", async () => {
    vi.mocked(consoleApi.getFleetTerminals)
      .mockRejectedValueOnce(new Error("timeout"))
      .mockResolvedValueOnce(registry({ terminals: [OLD] }));
    useConsoleStore.setState({ fleetTerminals: registry() });
    render(<FleetWorkspace />);

    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    await screen.findByRole("alert");
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));

    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    expect(within(table()).getAllByRole("row")).toHaveLength(2);
    expect(within(table()).getByText("Old Till")).toBeInTheDocument();
  });
});
