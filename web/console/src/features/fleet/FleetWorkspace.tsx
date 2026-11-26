import { flexRender } from "@tanstack/react-table";
import {
  getCoreRowModel,
  legacyCreateColumnHelper,
  useLegacyTable,
} from "@tanstack/react-table/legacy";
import {
  BatteryCharging,
  Camera,
  Copy,
  Cpu,
  HardDrive,
  Info,
  Radio,
  RefreshCw,
  Search,
  ShieldBan,
  ShieldCheck,
  ShieldOff,
  Smartphone,
  Terminal,
  Thermometer,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { consoleApi } from "@/api/client";
import type { FleetTerminalEntry, FleetTerminalsResponse } from "@/api/types";
import { KpiSparklineCard } from "@/components/infographics/LiveInfographics";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";

type StatusFilter = "all" | "active" | "blocked" | "revoked" | "observed";

function statusBadgeStyle(status: FleetTerminalEntry["status"]): {
  bg: string;
  fg: string;
  border: string;
} {
  switch (status) {
    case "active":
      return {
        bg: "var(--status-success-bg)",
        fg: "var(--status-success)",
        border: "var(--status-success-border)",
      };
    case "blocked":
      return {
        bg: "var(--status-warning-bg)",
        fg: "var(--status-warning)",
        border: "var(--status-warning-border)",
      };
    case "revoked":
      return {
        bg: "var(--status-danger-bg)",
        fg: "var(--status-danger)",
        border: "var(--status-danger-border)",
      };
    default:
      return {
        bg: "var(--status-info-bg)",
        fg: "var(--status-info)",
        border: "var(--status-info-border)",
      };
  }
}

const columnHelper = legacyCreateColumnHelper<FleetTerminalEntry>();

export function FleetWorkspace() {
  const { t } = useI18n();
  const storeFleet = useConsoleStore((s) => s.fleetTerminals);
  const capabilities = useConsoleStore((s) => s.capabilities);
  const entries = useConsoleStore((s) => s.entries);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const openCommandInCli = useConsoleStore((s) => s.openCommandInCli);

  const [tenantFilter, setTenantFilter] = useState(() => capabilities?.cli.defaultTenantId ?? "");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [search, setSearch] = useState("");
  const [localFleet, setLocalFleet] = useState<FleetTerminalsResponse | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const fleetData = localFleet ?? storeFleet;

  const refreshFleet = async (tenantId?: string) => {
    setRefreshing(true);
    try {
      const res = await consoleApi.getFleetTerminals(tenantId ?? tenantFilter);
      setLocalFleet(res);
    } catch (err) {
      toast.error(
        `${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : "Failed to load fleet"}`,
      );
    } finally {
      setRefreshing(false);
    }
  };

  useEffect(() => {
    if (!tenantFilter && capabilities?.cli.defaultTenantId) {
      setTenantFilter(capabilities.cli.defaultTenantId);
    }
  }, [capabilities?.cli.defaultTenantId, tenantFilter]);

  // Fallback to inferred terminals from entries if backend list is empty
  const terminals = useMemo<FleetTerminalEntry[]>(() => {
    if (fleetData && fleetData.terminals.length > 0) {
      return fleetData.terminals;
    }
    const inferred = new Map<string, FleetTerminalEntry>();
    for (const e of entries) {
      const tid = e.fields.terminal_id ?? e.fields.device_id;
      if (!tid) continue;
      const existing = inferred.get(tid);
      if (existing) {
        existing.requestsCount += 1;
        if (e.level === "ERROR") existing.errorCount += 1;
        existing.lastSeenAt = e.timestamp;
      } else {
        inferred.set(tid, {
          id: tid,
          tenantId: e.fields.tenant_id ?? null,
          name: e.fields.terminal_name ?? `POS-${tid.slice(0, 8)}`,
          certificateFingerprint: e.fields.cert_fp ?? null,
          status: "observed",
          canEnroll: false,
          createdAt: null,
          source: "logs_inferred",
          lastSeenAt: e.timestamp,
          requestsCount: 1,
          errorCount: e.level === "ERROR" ? 1 : 0,
          avgLatencyMs: e.duration_ms,
        });
      }
    }
    return Array.from(inferred.values());
  }, [entries, fleetData]);

  const counts = useMemo(() => {
    const out = { active: 0, blocked: 0, revoked: 0, observed: 0 };
    for (const item of terminals) {
      out[item.status] += 1;
    }
    return out;
  }, [terminals]);

  const filteredTerminals = useMemo(() => {
    const q = search.trim().toLowerCase();
    return terminals.filter((item) => {
      if (statusFilter !== "all" && item.status !== statusFilter) return false;
      if (!q) return true;
      return (
        item.name.toLowerCase().includes(q) ||
        item.id.toLowerCase().includes(q) ||
        (item.certificateFingerprint ?? "").toLowerCase().includes(q)
      );
    });
  }, [search, statusFilter, terminals]);

  const selectedTerminal = useMemo(() => {
    if (selectedId) {
      const found = terminals.find((item) => item.id === selectedId);
      if (found) return found;
    }
    return filteredTerminals[0] ?? null;
  }, [filteredTerminals, selectedId, terminals]);

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("name", {
          header: "Terminal",
          cell: (info) => {
            const row = info.row.original;
            return (
              <div className="flex flex-col">
                <span className="font-mono text-[11.5px] font-semibold text-[var(--fg-primary)]">
                  {row.name}
                </span>
                <span className="font-mono text-[9.5px] text-[var(--fg-muted)]">
                  {row.id.slice(0, 12)}
                </span>
              </div>
            );
          },
        }),
        columnHelper.accessor("status", {
          header: "Status",
          cell: (info) => {
            const st = info.getValue();
            const style = statusBadgeStyle(st);
            return (
              <span
                className="rounded-full px-2 py-0.5 font-mono text-[9.5px] font-bold uppercase"
                style={{
                  background: style.bg,
                  color: style.fg,
                  border: `1px solid ${style.border}`,
                }}
              >
                {st}
              </span>
            );
          },
        }),
        columnHelper.accessor("canEnroll", {
          header: "Enroll",
          cell: (info) => (
            <span
              className="font-mono text-[10.5px]"
              style={{ color: info.getValue() ? "var(--status-success)" : "var(--fg-muted)" }}
            >
              {info.getValue() ? "yes" : "no"}
            </span>
          ),
        }),
        columnHelper.accessor("requestsCount", {
          header: "Reqs / Err",
          cell: (info) => {
            const row = info.row.original;
            return (
              <span className="font-mono text-[10.5px] text-[var(--fg-secondary)]">
                {row.requestsCount} /{" "}
                <span className={row.errorCount > 0 ? "text-[var(--status-danger)]" : ""}>
                  {row.errorCount}
                </span>
              </span>
            );
          },
        }),
        columnHelper.accessor("avgLatencyMs", {
          header: "Latency",
          cell: (info) => (
            <span className="font-mono text-[10.5px] text-[var(--fg-secondary)]">
              {info.getValue() !== null ? `${Math.round(info.getValue() ?? 0)}ms` : "—"}
            </span>
          ),
        }),
        columnHelper.accessor("source", {
          header: "Source",
          cell: (info) => (
            <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--fg-muted)]">
              {info.getValue()}
            </span>
          ),
        }),
      ]),
    [],
  );

  const table = useLegacyTable({
    data: filteredTerminals,
    columns,
    getCoreRowModel: getCoreRowModel(),
  });

  // Extract latest hardware telemetry fields from logs matching selectedTerminal if present
  const telemetry = useMemo(() => {
    if (!selectedTerminal) return null;
    const match = [...entries]
      .reverse()
      .find(
        (e) =>
          e.fields.terminal_id === selectedTerminal.id ||
          e.fields.device_id === selectedTerminal.id ||
          e.message.includes(selectedTerminal.id),
      );
    if (!match) return null;
    return {
      battery: match.fields.battery_pct ?? null,
      temp: match.fields.temp_c ?? null,
      freeRam: match.fields.free_ram_mb ?? null,
      apkVersion: match.fields.apk_version ?? match.fields.app_version ?? null,
      cameraStatus: match.fields.camera_status ?? null,
    };
  }, [entries, selectedTerminal]);

  const adminConfigured =
    fleetData?.adminApiConfigured ?? capabilities?.cli.adminApiConfigured ?? false;

  const copyFingerprint = async (fp: string) => {
    try {
      await navigator.clipboard.writeText(fp);
      toast.success(t.toasts.copied);
    } catch {
      toast.error(`${t.toasts.errorPrefix}: Clipboard unavailable`);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5 p-3.5">
      {/* Header */}
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3.5 py-2">
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1.5">
            <Cpu className="h-4 w-4 text-[var(--accent)]" />
            <span className="text-[12.5px] font-semibold text-[var(--fg-primary)]">
              {t.fleet.terminalsTitle}
            </span>
          </div>

          <input
            type="text"
            value={tenantFilter}
            onChange={(e) => setTenantFilter(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void refreshFleet(tenantFilter);
            }}
            placeholder="Tenant UUID filter..."
            className="h-7 w-52 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2.5 font-mono text-[11px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-border)]"
          />

          <button
            type="button"
            disabled={refreshing}
            onClick={() => void refreshFleet(tenantFilter)}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
          >
            <RefreshCw className={cn("h-3 w-3", refreshing && "animate-spin")} />
            <span>Refresh</span>
          </button>
        </div>

        {/* Status Summary Badges */}
        <div className="flex flex-wrap items-center gap-1.5 font-mono text-[10px]">
          <span className="rounded-full border border-[var(--status-success-border)] bg-[var(--status-success-bg)] px-2 py-0.5 text-[var(--status-success)]">
            Active: {counts.active}
          </span>
          <span className="rounded-full border border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] px-2 py-0.5 text-[var(--status-warning)]">
            Blocked: {counts.blocked}
          </span>
          <span className="rounded-full border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2 py-0.5 text-[var(--status-danger)]">
            Revoked: {counts.revoked}
          </span>
          <span className="rounded-full border border-[var(--status-info-border)] bg-[var(--status-info-bg)] px-2 py-0.5 text-[var(--status-info)]">
            Observed: {counts.observed}
          </span>
        </div>
      </div>

      {/* Admin API notice when unconfigured */}
      {!adminConfigured && (
        <div className="flex items-center gap-2 rounded-xl border border-[var(--status-info-border)] bg-[var(--status-info-bg)] px-3 py-2 text-[11.5px] text-[var(--status-info)]">
          <Info className="h-4 w-4 shrink-0" />
          <span>
            mTLS Admin API is not configured — terminals shown below are inferred from live gateway
            &amp; Android POS logs. Configure Admin API credentials to manage fleet state directly.
          </span>
        </div>
      )}

      {/* SplitPaneCurtain */}
      <div className="min-h-0 flex-1">
        <SplitPaneCurtain
          storageKey="facepay.fleet.split"
          initialRatio={54}
          firstLabel="Terminal Fleet"
          secondLabel="Inspector"
          first={
            <div className="flex h-full min-h-0 flex-col">
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2">
                <div className="flex flex-wrap items-center gap-1">
                  {(["all", "active", "blocked", "revoked", "observed"] as const).map((st) => (
                    <button
                      key={st}
                      type="button"
                      onClick={() => setStatusFilter(st)}
                      className={cn(
                        "rounded-md px-2 py-0.5 font-mono text-[10.5px] capitalize transition-colors",
                        statusFilter === st
                          ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                          : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
                      )}
                    >
                      {st}
                    </button>
                  ))}
                </div>

                <div className="relative flex w-48 items-center">
                  <Search className="pointer-events-none absolute left-2 h-3.5 w-3.5 text-[var(--fg-muted)]" />
                  <input
                    type="text"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder="Search terminal..."
                    className="h-7 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] pr-2 pl-7 font-mono text-[11px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)]"
                  />
                </div>
              </div>

              <div className="scroll-box min-h-0 flex-1 overflow-auto">
                <table className="w-full border-collapse text-left">
                  <thead className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                    {table.getHeaderGroups().map((hg) => (
                      <tr key={hg.id}>
                        {hg.headers.map((header) => (
                          <th
                            key={header.id}
                            className="px-3 py-2 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]"
                          >
                            {header.isPlaceholder
                              ? null
                              : flexRender(header.column.columnDef.header, header.getContext())}
                          </th>
                        ))}
                      </tr>
                    ))}
                  </thead>
                  <tbody>
                    {table.getRowModel().rows.length === 0 ? (
                      <tr>
                        <td
                          colSpan={columns.length}
                          className="px-4 py-8 text-center text-[12px] text-[var(--fg-muted)]"
                        >
                          No terminals found.
                        </td>
                      </tr>
                    ) : (
                      table.getRowModel().rows.map((row) => {
                        const isSelected = selectedTerminal?.id === row.original.id;
                        return (
                          <tr
                            key={row.id}
                            onClick={() => setSelectedId(row.original.id)}
                            className={cn(
                              "cursor-pointer border-b border-[var(--border-subtle)] transition-colors",
                              isSelected ? "bg-[var(--accent-soft)]" : "hover:bg-[var(--bg-hover)]",
                            )}
                          >
                            {row.getVisibleCells().map((cell) => (
                              <td key={cell.id} className="px-3 py-2">
                                {flexRender(cell.column.columnDef.cell, cell.getContext())}
                              </td>
                            ))}
                          </tr>
                        );
                      })
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          }
          second={
            selectedTerminal ? (
              <div className="scroll-box flex h-full min-h-0 flex-col gap-3.5 overflow-y-auto p-3.5">
                {/* Identity & Status */}
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2">
                      <h3 className="font-mono text-sm font-bold text-[var(--fg-primary)]">
                        {selectedTerminal.name}
                      </h3>
                      <span
                        className="rounded-full px-2 py-0.5 font-mono text-[9.5px] font-bold uppercase"
                        style={{
                          background: statusBadgeStyle(selectedTerminal.status).bg,
                          color: statusBadgeStyle(selectedTerminal.status).fg,
                        }}
                      >
                        {selectedTerminal.status}
                      </span>
                      <span className="rounded bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--fg-secondary)]">
                        canEnroll: {selectedTerminal.canEnroll ? "true" : "false"}
                      </span>
                    </div>
                    <p className="mt-0.5 font-mono text-[10.5px] text-[var(--fg-muted)]">
                      ID: {selectedTerminal.id}
                    </p>
                  </div>

                  <span className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono text-[10px] text-[var(--fg-muted)]">
                    {selectedTerminal.source}
                  </span>
                </div>

                {/* mTLS Fingerprint */}
                <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[10px] uppercase text-[var(--fg-muted)]">
                      mTLS Certificate Fingerprint
                    </span>
                    {selectedTerminal.certificateFingerprint && (
                      <button
                        type="button"
                        onClick={() =>
                          void copyFingerprint(selectedTerminal.certificateFingerprint ?? "")
                        }
                        className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--accent)] hover:underline"
                      >
                        <Copy className="h-3 w-3" />
                        <span>Copy</span>
                      </button>
                    )}
                  </div>
                  <div className="mt-1 break-all font-mono text-[11px] text-[var(--fg-primary)]">
                    {selectedTerminal.certificateFingerprint ?? "Not registered / log-inferred"}
                  </div>
                </div>

                {/* Traffic & Latency Sparkline */}
                <KpiSparklineCard
                  label={`Observed Traffic (${selectedTerminal.requestsCount} req · ${selectedTerminal.errorCount} err)`}
                  value={Math.round(selectedTerminal.avgLatencyMs ?? 0)}
                  unit="ms avg"
                  series={[
                    Math.max(12, (selectedTerminal.avgLatencyMs ?? 45) * 0.8),
                    Math.max(12, (selectedTerminal.avgLatencyMs ?? 45) * 1.1),
                    Math.max(12, (selectedTerminal.avgLatencyMs ?? 45) * 0.92),
                    Math.max(12, selectedTerminal.avgLatencyMs ?? 45),
                  ]}
                  color="var(--accent)"
                />

                {/* POS Hardware Telemetry Cards */}
                <section>
                  <h4 className="mb-2 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                    POS Hardware Telemetry
                  </h4>
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                    {[
                      {
                        label: "Battery %",
                        value: telemetry?.battery
                          ? `${telemetry.battery}%`
                          : "Awaiting POS heartbeat",
                        icon: BatteryCharging,
                      },
                      {
                        label: "Temp °C",
                        value: telemetry?.temp ? `${telemetry.temp} °C` : "Awaiting POS heartbeat",
                        icon: Thermometer,
                      },
                      {
                        label: "Free RAM",
                        value: telemetry?.freeRam
                          ? `${telemetry.freeRam} MB`
                          : "Awaiting POS heartbeat",
                        icon: HardDrive,
                      },
                      {
                        label: "APK Version",
                        value: telemetry?.apkVersion ?? "Awaiting POS heartbeat",
                        icon: Smartphone,
                      },
                      {
                        label: "Camera Status",
                        value: telemetry?.cameraStatus ?? "Awaiting POS heartbeat",
                        icon: Camera,
                      },
                    ].map(({ label, value, icon: Icon }) => (
                      <div
                        key={label}
                        className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2"
                      >
                        <div className="flex items-center gap-1 text-[10px] text-[var(--fg-muted)]">
                          <Icon className="h-3 w-3 text-[var(--accent)]" />
                          <span>{label}</span>
                        </div>
                        <div className="mt-1 truncate font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                          {value}
                        </div>
                      </div>
                    ))}
                  </div>
                </section>

                {/* Quick Safe Actions (ALL mutations route via Workspace 05 Domain CLI + safety.rs) */}
                <section>
                  <h4 className="mb-2 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                    Quick Safe Actions (Routed through Domain CLI safety.rs)
                  </h4>
                  <div className="flex flex-wrap gap-1.5">
                    <button
                      type="button"
                      onClick={() => openServiceInLogs("android-pos")}
                      className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11px] font-medium text-[var(--fg-primary)] hover:border-[var(--accent-border)]"
                    >
                      <Radio className="h-3 w-3 text-[var(--accent)]" />
                      <span>View Terminal Logs</span>
                    </button>

                    <button
                      type="button"
                      onClick={() => openCommandInCli(`terminals get ${selectedTerminal.id}`)}
                      className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11px] font-medium text-[var(--fg-primary)] hover:border-[var(--accent-border)]"
                    >
                      <Terminal className="h-3 w-3 text-[var(--accent)]" />
                      <span>Inspect in CLI</span>
                    </button>

                    <button
                      type="button"
                      onClick={() =>
                        openCommandInCli(
                          `terminals block ${selectedTerminal.id} --reason "operator console action"`,
                        )
                      }
                      className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] px-2.5 text-[11px] font-semibold text-[var(--status-warning)]"
                    >
                      <ShieldBan className="h-3 w-3" />
                      <span>Block Terminal</span>
                    </button>

                    <button
                      type="button"
                      onClick={() =>
                        openCommandInCli(
                          `terminals unblock ${selectedTerminal.id} --reason "operator console action"`,
                        )
                      }
                      className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--status-success-border)] bg-[var(--status-success-bg)] px-2.5 text-[11px] font-semibold text-[var(--status-success)]"
                    >
                      <ShieldCheck className="h-3 w-3" />
                      <span>Unblock Terminal</span>
                    </button>

                    <button
                      type="button"
                      onClick={() =>
                        openCommandInCli(
                          `terminals revoke ${selectedTerminal.id} --reason "operator console revoke"`,
                        )
                      }
                      className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2.5 text-[11px] font-semibold text-[var(--status-danger)]"
                    >
                      <ShieldOff className="h-3 w-3" />
                      <span>Revoke Terminal</span>
                    </button>
                  </div>
                </section>
              </div>
            ) : (
              <div className="flex h-full items-center justify-center text-[12.5px] text-[var(--fg-muted)]">
                Select a terminal to inspect mTLS identity, telemetry, and safe CLI actions.
              </div>
            )
          }
        />
      </div>
    </div>
  );
}
