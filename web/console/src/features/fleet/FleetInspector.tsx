import {
  BatteryCharging,
  Camera,
  Copy,
  HardDrive,
  Radio,
  ShieldBan,
  ShieldCheck,
  ShieldOff,
  Smartphone,
  Terminal,
  Thermometer,
} from "lucide-react";
import { useMemo } from "react";
import { toast } from "sonner";
import type { FleetTerminalEntry, FleetTerminalStatus } from "@/api/types";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/focusRing";
import { useConsoleStore } from "@/store/useConsoleStore";
import {
  type ActionBlocker,
  latestTelemetry,
  normalizeStatus,
  type TerminalActionId,
  terminalActions,
} from "./fleetModel";

const STATUS_TONE: Record<FleetTerminalStatus, string> = {
  active: "success",
  blocked: "warning",
  revoked: "danger",
  observed: "info",
};

export function useStatusLabels(): Record<FleetTerminalStatus, string> {
  const { t } = useI18n();
  return {
    active: t.fleet.statusActive,
    blocked: t.fleet.statusBlocked,
    revoked: t.fleet.revoked,
    observed: t.fleet.statusObserved,
  };
}

export function StatusBadge({ status }: { status: FleetTerminalStatus }) {
  const labels = useStatusLabels();
  const tone = STATUS_TONE[status];
  return (
    <span
      className="inline-block rounded-full border px-2 py-0.5 font-mono text-[9.5px] font-bold uppercase"
      style={{
        background: `var(--status-${tone}-bg)`,
        color: `var(--status-${tone})`,
        borderColor: `var(--status-${tone}-border)`,
      }}
    >
      {labels[status]}
    </span>
  );
}

function formatTimestamp(ts: string | null): string {
  if (!ts) return "—";
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts;
  return `${d.toISOString().slice(0, 19).replace("T", " ")} UTC`;
}

const ACTION_STYLE: Record<TerminalActionId, { icon: typeof Terminal; tone: string | null }> = {
  show: { icon: Terminal, tone: null },
  block: { icon: ShieldBan, tone: "warning" },
  unblock: { icon: ShieldCheck, tone: "success" },
  revoke: { icon: ShieldOff, tone: "danger" },
};

export interface FleetInspectorProps {
  terminal: FleetTerminalEntry;
  adminConfigured: boolean;
  tenantId: string | null;
}

export function FleetInspector({ terminal, adminConfigured, tenantId }: FleetInspectorProps) {
  const { t } = useI18n();
  const f = t.fleet;
  const entries = useConsoleStore((s) => s.entries);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const openCommandInCli = useConsoleStore((s) => s.openCommandInCli);

  const status = normalizeStatus(terminal.status);
  const telemetry = useMemo(() => latestTelemetry(entries, terminal.id), [entries, terminal.id]);
  const actions = terminalActions(terminal, { adminConfigured, tenantId });

  const actionLabel: Record<TerminalActionId, string> = {
    show: f.actionShow,
    block: f.actionBlock,
    unblock: f.actionUnblock,
    revoke: f.actionRevoke,
  };
  const blockerLabel: Record<Exclude<ActionBlocker, null>, string> = {
    admin_api_missing: f.blockerAdmin,
    not_registered: f.blockerNotRegistered,
    invalid_id: f.blockerInvalidId,
    wrong_status: f.blockerStatus,
  };

  const copyFingerprint = async (fp: string) => {
    try {
      await navigator.clipboard.writeText(fp);
      toast.success(t.toasts.copied);
    } catch {
      toast.error(`${t.toasts.errorPrefix}: ${f.copyFailed}`);
    }
  };

  const facts: Array<[string, string]> = [
    [f.requests, String(terminal.requestsCount)],
    [f.errors, String(terminal.errorCount)],
    [
      f.avgLatency,
      terminal.avgLatencyMs === null ? "—" : `${Math.round(terminal.avgLatencyMs)} ms`,
    ],
    [f.lastSeen, formatTimestamp(terminal.lastSeenAt)],
    [f.registered, formatTimestamp(terminal.createdAt)],
    [f.tenant, terminal.tenantId ?? "—"],
  ];

  const telemetryRows = telemetry
    ? [
        {
          label: f.battery,
          value: telemetry.battery && `${telemetry.battery}%`,
          icon: BatteryCharging,
        },
        {
          label: f.temperature,
          value: telemetry.temperature && `${telemetry.temperature} °C`,
          icon: Thermometer,
        },
        {
          label: f.freeRam,
          value: telemetry.freeRam && `${telemetry.freeRam} MB`,
          icon: HardDrive,
        },
        { label: f.apkVersion, value: telemetry.apkVersion, icon: Smartphone },
        { label: f.camera, value: telemetry.camera, icon: Camera },
      ]
    : [];

  return (
    <ScrollArea
      role="region"
      aria-label={`${f.inspectTerminal}: ${terminal.name}`}
      className="h-full"
      viewportClassName="flex flex-col gap-3 p-3"
    >
      <header className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="truncate font-mono text-sm font-bold text-[var(--fg-primary)]">
              {terminal.name}
            </h3>
            <StatusBadge status={status} />
          </div>
          <p className="mt-0.5 break-all font-mono text-[10.5px] text-[var(--fg-muted)]">
            {terminal.id}
          </p>
        </div>
        <span className="shrink-0 rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono text-[10px] text-[var(--fg-muted)]">
          {terminal.source === "admin_api" ? f.sourceRegistry : f.sourceLogs}
        </span>
      </header>

      <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
        <div className="flex items-center justify-between gap-2">
          <h4 className="font-mono text-[10px] uppercase text-[var(--fg-muted)]">
            {f.fingerprint}
          </h4>
          {terminal.certificateFingerprint && (
            <button
              type="button"
              onClick={() => void copyFingerprint(terminal.certificateFingerprint ?? "")}
              className={cn(
                FOCUS_RING,
                "inline-flex items-center gap-1 rounded font-mono text-[10px] text-[var(--accent)] hover:underline",
              )}
            >
              <Copy className="h-3 w-3" aria-hidden="true" />
              <span>{f.copy}</span>
            </button>
          )}
        </div>
        <p
          className={cn(
            "mt-1 break-all font-mono text-[11px]",
            terminal.certificateFingerprint ? "text-[var(--fg-primary)]" : "text-[var(--fg-muted)]",
          )}
        >
          {terminal.certificateFingerprint ?? f.fingerprintMissing}
        </p>
      </div>

      <section aria-label={f.traffic}>
        <h4 className="mb-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
          {f.traffic}
        </h4>
        <dl className="grid grid-cols-2 gap-1.5 2xl:grid-cols-3">
          {facts.map(([label, value]) => (
            <div
              key={label}
              className="min-w-0 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2"
            >
              <dt className="text-[10px] text-[var(--fg-muted)]">{label}</dt>
              <dd
                className="mt-0.5 truncate font-mono text-[11px] font-semibold text-[var(--fg-primary)]"
                title={value}
              >
                {value}
              </dd>
            </div>
          ))}
        </dl>
      </section>

      <section aria-label={f.telemetry}>
        <h4 className="mb-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
          {f.telemetry}
        </h4>
        {telemetryRows.length === 0 ? (
          <p className="rounded-lg border border-dashed border-[var(--border-subtle)] p-2.5 text-[11px] text-[var(--fg-muted)]">
            {f.telemetryEmpty}
          </p>
        ) : (
          <dl className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
            {telemetryRows.map(({ label, value, icon: Icon }) => (
              <div
                key={label}
                className="min-w-0 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2"
              >
                <dt className="flex items-center gap-1 text-[10px] text-[var(--fg-muted)]">
                  <Icon className="h-3 w-3 text-[var(--accent)]" aria-hidden="true" />
                  {label}
                </dt>
                <dd className="mt-0.5 truncate font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                  {value ?? "—"}
                </dd>
              </div>
            ))}
          </dl>
        )}
      </section>

      <section aria-label={f.actionsTitle}>
        <h4 className="mb-1 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
          {f.actionsTitle}
        </h4>
        <p className="mb-2 text-[11px] text-[var(--fg-secondary)]">{f.actionsHint}</p>
        <div className="flex flex-wrap gap-1.5">
          <button
            type="button"
            onClick={() => openServiceInLogs("android-pos")}
            className={cn(
              FOCUS_RING,
              "inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11px] font-medium text-[var(--fg-primary)] hover:border-[var(--accent-border)]",
            )}
          >
            <Radio className="h-3 w-3 text-[var(--accent)]" aria-hidden="true" />
            <span>{f.viewLogs}</span>
          </button>
          {actions.map((action) => {
            const { icon: Icon, tone } = ACTION_STYLE[action.id];
            const disabled = action.blocker !== null;
            const reason = action.blocker ? blockerLabel[action.blocker] : undefined;
            return (
              <button
                key={action.id}
                type="button"
                disabled={disabled}
                title={reason ?? action.command.trim()}
                aria-label={`${actionLabel[action.id]}${action.irreversible ? ` (${f.irreversible})` : ""}${reason ? ` — ${reason}` : ""}`}
                onClick={() => openCommandInCli(action.command)}
                className={cn(
                  FOCUS_RING,
                  "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2.5 text-[11px] font-semibold disabled:cursor-not-allowed disabled:opacity-45",
                )}
                style={
                  tone
                    ? {
                        borderColor: `var(--status-${tone}-border)`,
                        background: `var(--status-${tone}-bg)`,
                        color: `var(--status-${tone})`,
                      }
                    : {
                        borderColor: "var(--border-subtle)",
                        background: "var(--bg-surface)",
                        color: "var(--fg-primary)",
                      }
                }
              >
                <Icon className="h-3 w-3" aria-hidden="true" />
                <span>{actionLabel[action.id]}</span>
              </button>
            );
          })}
        </div>
      </section>
    </ScrollArea>
  );
}
