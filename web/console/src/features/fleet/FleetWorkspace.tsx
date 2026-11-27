import { flexRender } from "@tanstack/react-table";
import {
  getCoreRowModel,
  legacyCreateColumnHelper,
  useLegacyTable,
} from "@tanstack/react-table/legacy";
import { AlertTriangle, Cpu, Info, RefreshCw, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { consoleApi } from "@/api/client";
import type { FleetTerminalEntry, FleetTerminalsResponse } from "@/api/types";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/focusRing";
import { useConsoleStore } from "@/store/useConsoleStore";
import { FleetInspector, StatusBadge, useStatusLabels } from "./FleetInspector";
import {
  countByStatus,
  filterTerminals,
  inferTerminalsFromEntries,
  normalizeStatus,
  STATUS_FILTERS,
  type StatusFilter,
} from "./fleetModel";

const columnHelper = legacyCreateColumnHelper<FleetTerminalEntry>();

function formatLatency(ms: number | null): string {
  return ms === null || !Number.isFinite(ms) ? "—" : `${Math.round(ms)} ms`;
}

export function FleetWorkspace() {
  const { t } = useI18n();
  const f = t.fleet;
  const statusLabels = useStatusLabels();
  const storeFleet = useConsoleStore((s) => s.fleetTerminals);
  const capabilities = useConsoleStore((s) => s.capabilities);
  const entries = useConsoleStore((s) => s.entries);

  const [tenantFilter, setTenantFilter] = useState(() => capabilities?.cli.defaultTenantId ?? "");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [search, setSearch] = useState("");
  const [localFleet, setLocalFleet] = useState<FleetTerminalsResponse | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const fleetData = localFleet ?? storeFleet;

  const refreshFleet = async () => {
    setRefreshing(true);
    try {
      const res = await consoleApi.getFleetTerminals(tenantFilter);
      setLocalFleet(res);
      setLoadError(null);
    } catch (err) {
      const message = err instanceof Error ? err.message : f.loadError;
      setLoadError(message);
      toast.error(`${t.toasts.errorPrefix}: ${message}`);
    } finally {
      setRefreshing(false);
    }
  };

  useEffect(() => {
    if (!tenantFilter && capabilities?.cli.defaultTenantId) {
      setTenantFilter(capabilities.cli.defaultTenantId);
    }
  }, [capabilities?.cli.defaultTenantId, tenantFilter]);

  const terminals = useMemo<FleetTerminalEntry[]>(() => {
    if (fleetData && fleetData.terminals.length > 0) return fleetData.terminals;
    return inferTerminalsFromEntries(entries);
  }, [entries, fleetData]);

  const counts = useMemo(() => countByStatus(terminals), [terminals]);

  const filteredTerminals = useMemo(
    () => filterTerminals(terminals, statusFilter, search),
    [search, statusFilter, terminals],
  );

  const selectedTerminal = useMemo(() => {
    if (selectedId) {
      const found = filteredTerminals.find((item) => item.id === selectedId);
      if (found) return found;
    }
    return filteredTerminals[0] ?? null;
  }, [filteredTerminals, selectedId]);

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("name", {
          header: f.colTerminal,
          cell: (info) => {
            const row = info.row.original;
            return (
              <div className="flex min-w-0 flex-col">
                <span className="truncate font-mono text-[11.5px] font-semibold text-[var(--fg-primary)]">
                  {row.name}
                </span>
                <span className="truncate font-mono text-[9.5px] text-[var(--fg-muted)]">
                  {row.id}
                </span>
              </div>
            );
          },
        }),
        columnHelper.accessor("status", {
          header: f.colStatus,
          cell: (info) => <StatusBadge status={normalizeStatus(info.getValue())} />,
        }),
        columnHelper.accessor("canEnroll", {
          header: f.colEnroll,
          cell: (info) => {
            const value = info.getValue();
            return (
              <span
                className="font-mono text-[10.5px]"
                style={{ color: value ? "var(--status-success)" : "var(--fg-muted)" }}
              >
                {value === null ? "—" : value ? f.yes : f.no}
              </span>
            );
          },
        }),
        columnHelper.accessor("requestsCount", {
          header: f.colTraffic,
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
          header: f.colLatency,
          cell: (info) => (
            <span className="font-mono text-[10.5px] text-[var(--fg-secondary)]">
              {formatLatency(info.getValue())}
            </span>
          ),
        }),
        columnHelper.accessor("source", {
          header: f.colSource,
          cell: (info) => (
            <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--fg-muted)]">
              {info.getValue() === "admin_api" ? f.sourceRegistry : f.sourceLogs}
            </span>
          ),
        }),
      ]),
    [f],
  );

  const table = useLegacyTable({
    data: filteredTerminals,
    columns,
    getCoreRowModel: getCoreRowModel(),
  });

  const adminConfigured =
    fleetData?.adminApiConfigured ?? capabilities?.cli.adminApiConfigured ?? false;
  const registryError = loadError ?? fleetData?.error ?? null;
  const tenantId = fleetData?.tenantId ?? (tenantFilter.trim() || null);

  const summary = [
    { key: "active", tone: "success", count: counts.active },
    { key: "blocked", tone: "warning", count: counts.blocked },
    { key: "revoked", tone: "danger", count: counts.revoked },
    { key: "observed", tone: "info", count: counts.observed },
  ] as const;

  const tablePane = (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2">
        <fieldset aria-label={f.statusFilterLabel} className="flex flex-wrap items-center gap-1">
          {STATUS_FILTERS.map((st) => (
            <button
              key={st}
              type="button"
              aria-pressed={statusFilter === st}
              onClick={() => setStatusFilter(st)}
              className={cn(
                FOCUS_RING,
                "rounded-md px-2 py-0.5 font-mono text-[10.5px]",
                statusFilter === st
                  ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                  : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
              )}
            >
              {st === "all" ? t.common.all : statusLabels[st]}
            </button>
          ))}
        </fieldset>

        <label className="relative flex w-52 min-w-0 items-center">
          <span className="sr-only">{f.searchLabel}</span>
          <Search
            className="pointer-events-none absolute left-2 h-3.5 w-3.5 text-[var(--fg-muted)]"
            aria-hidden="true"
          />
          <input
            type="search"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={f.searchPlaceholder}
            className={cn(
              FOCUS_RING,
              "h-7 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] pr-2 pl-7 font-mono text-[11px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)]",
            )}
          />
        </label>
      </div>

      <ScrollArea className="flex-1" axis="both">
        {terminals.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-1.5 p-6 text-center">
            <Cpu className="h-6 w-6 text-[var(--fg-muted)]" aria-hidden="true" />
            <p className="text-[12.5px] font-semibold text-[var(--fg-primary)]">{f.emptyTitle}</p>
            <p className="max-w-md text-[11.5px] text-[var(--fg-muted)]">{f.emptyBody}</p>
          </div>
        ) : (
          <table className="w-full border-collapse text-left" aria-label={f.tableLabel}>
            <thead className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]">
              {table.getHeaderGroups().map((hg) => (
                <tr key={hg.id}>
                  {hg.headers.map((header) => (
                    <th
                      key={header.id}
                      scope="col"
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
                    {f.noMatches}
                  </td>
                </tr>
              ) : (
                table.getRowModel().rows.map((row) => {
                  const isSelected = selectedTerminal?.id === row.original.id;
                  return (
                    <tr
                      key={row.id}
                      tabIndex={0}
                      aria-selected={isSelected}
                      onClick={() => setSelectedId(row.original.id)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter" || event.key === " ") {
                          event.preventDefault();
                          setSelectedId(row.original.id);
                        }
                      }}
                      className={cn(
                        FOCUS_RING,
                        "cursor-pointer border-b border-[var(--border-subtle)]",
                        isSelected ? "bg-[var(--accent-soft)]" : "hover:bg-[var(--bg-hover)]",
                      )}
                    >
                      {row.getVisibleCells().map((cell) => (
                        <td key={cell.id} className="max-w-[220px] px-3 py-2">
                          {flexRender(cell.column.columnDef.cell, cell.getContext())}
                        </td>
                      ))}
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        )}
      </ScrollArea>
    </div>
  );

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-[var(--border-subtle)] px-3 py-2">
        <h2 className="flex shrink-0 items-center gap-1.5 text-[12.5px] font-semibold text-[var(--fg-primary)]">
          <Cpu className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
          {f.terminalsTitle}
        </h2>

        <label className="flex min-w-0 items-center">
          <span className="sr-only">{f.tenantLabel}</span>
          <input
            type="text"
            value={tenantFilter}
            onChange={(e) => setTenantFilter(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void refreshFleet();
            }}
            placeholder={f.tenantPlaceholder}
            spellCheck={false}
            className={cn(
              FOCUS_RING,
              "h-7 w-64 min-w-0 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2.5 font-mono text-[11px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)]",
            )}
          />
        </label>

        <button
          type="button"
          disabled={refreshing}
          aria-busy={refreshing}
          onClick={() => void refreshFleet()}
          className={cn(
            FOCUS_RING,
            "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)] disabled:opacity-50",
          )}
        >
          <RefreshCw
            className={cn("h-3 w-3", refreshing && "motion-safe:animate-spin")}
            aria-hidden="true"
          />
          <span>{f.refresh}</span>
        </button>

        <ul className="ml-auto hidden shrink-0 items-center gap-1.5 font-mono text-[10px] lg:flex">
          {summary.map(({ key, tone, count }) => (
            <li
              key={key}
              className="rounded-full border px-2 py-0.5"
              style={{
                borderColor: `var(--status-${tone}-border)`,
                background: `var(--status-${tone}-bg)`,
                color: `var(--status-${tone})`,
              }}
            >
              {statusLabels[key]}: {count}
            </li>
          ))}
        </ul>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
        {registryError && (
          <div
            role="alert"
            className="flex shrink-0 items-start gap-2 rounded-xl border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-3 py-2 text-[11.5px] text-[var(--status-danger)]"
          >
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
            <span className="min-w-0 break-words">
              {f.loadError}: {registryError}
            </span>
          </div>
        )}

        {!adminConfigured && (
          <div
            role="note"
            className="flex shrink-0 items-start gap-2 rounded-xl border border-[var(--status-info-border)] bg-[var(--status-info-bg)] px-3 py-2 text-[11.5px] text-[var(--status-info)]"
          >
            <Info className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
            <span>{f.bannerInferred}</span>
          </div>
        )}

        <div className="min-h-0 flex-1">
          <SplitPaneCurtain
            storageKey="facepay.fleet.split"
            initialRatio={56}
            minFirstPx={420}
            minSecondPx={300}
            firstLabel={f.tableLabel}
            secondLabel={f.inspectTerminal}
            first={tablePane}
            second={
              selectedTerminal ? (
                <FleetInspector
                  terminal={selectedTerminal}
                  adminConfigured={adminConfigured}
                  tenantId={tenantId}
                />
              ) : (
                <div className="flex h-full items-center justify-center p-6 text-center text-[12px] text-[var(--fg-muted)]">
                  {f.selectHint}
                </div>
              )
            }
          />
        </div>
      </div>
    </div>
  );
}
