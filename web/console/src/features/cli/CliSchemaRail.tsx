import { AlertTriangle, ChevronDown, ChevronRight, Loader2, Search } from "lucide-react";
import { useMemo, useState } from "react";
import type { CliCommandSchema } from "@/api/types";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { buildCommandTemplate, filterCommands, groupCommands, needsAdminApi } from "./cliHelpers";

function riskBadge(risk: CliCommandSchema["risk"]): { label: string; bg: string; fg: string } {
  if (risk === "confirm") {
    return { label: "CONFIRM", bg: "var(--status-danger-bg)", fg: "var(--status-danger)" };
  }
  if (risk === "mut") {
    return { label: "MUT", bg: "var(--status-warning-bg)", fg: "var(--status-warning)" };
  }
  return { label: "READ", bg: "var(--status-success-bg)", fg: "var(--status-success)" };
}

export interface CliSchemaRailProps {
  commands: readonly CliCommandSchema[] | null;
  error: string | null;
  adminApiConfigured: boolean;
  onSelectTemplate: (template: string) => void;
}

export function CliSchemaRail({
  commands,
  error,
  adminApiConfigured,
  onSelectTemplate,
}: CliSchemaRailProps) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(() => new Set());

  const grouped = useMemo(
    () => groupCommands(filterCommands(commands ?? [], query)),
    [commands, query],
  );
  const filtering = query.trim().length > 0;

  const toggleGroup = (group: string) => {
    setCollapsedGroups((prev) => {
      const next = new Set(prev);
      if (next.has(group)) next.delete(group);
      else next.add(group);
      return next;
    });
  };

  return (
    <PerimeterFrame
      as="aside"
      aria-label={t.cli.schemaTitle}
      className="flex w-[260px] shrink-0 flex-col overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)]"
    >
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
        <span className="font-mono text-[10.5px] font-bold uppercase tracking-wider text-[var(--fg-muted)]">
          {t.cli.schemaTitle}
        </span>
        <span className="font-mono text-[10px] text-[var(--fg-muted)]">
          {commands?.length ?? 0} {t.cli.commandsCount}
        </span>
      </div>

      <div className="border-b border-[var(--border-subtle)] p-2">
        <label className="flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2 focus-within:border-[var(--accent-border)]">
          <Search aria-hidden className="h-3 w-3 shrink-0 text-[var(--fg-muted)]" />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") setQuery("");
            }}
            placeholder={t.cli.schemaSearch}
            aria-label={t.cli.schemaSearch}
            disabled={!commands}
            className="min-w-0 flex-1 bg-transparent font-mono text-[11px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)]"
          />
        </label>
      </div>

      <ScrollArea className="flex-1" viewportClassName="p-2">
        {!commands && !error && (
          <div
            role="status"
            className="flex items-center justify-center gap-2 p-3 text-[11px] text-[var(--fg-muted)]"
          >
            <Loader2 aria-hidden className="h-3.5 w-3.5 animate-spin" />
            {t.cli.schemaLoading}
          </div>
        )}

        {!commands && error && (
          <div
            role="alert"
            className="m-1 flex flex-col gap-1 rounded-lg border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] p-2.5 text-[11px] text-[var(--status-danger)]"
          >
            <span className="flex items-center gap-1.5 font-semibold">
              <AlertTriangle aria-hidden className="h-3.5 w-3.5" />
              {t.cli.schemaError}
            </span>
            <span className="break-words font-mono text-[10.5px]">{error}</span>
          </div>
        )}

        {commands && grouped.length === 0 && (
          <div className="p-3 text-center text-[11px] text-[var(--fg-muted)]">
            {t.cli.schemaNoMatches}
          </div>
        )}

        {grouped.length > 0 && (
          <div className="flex flex-col gap-2">
            {grouped.map(([group, cmds]) => {
              const collapsed = !filtering && collapsedGroups.has(group);
              return (
                <div key={group}>
                  <button
                    type="button"
                    onClick={() => toggleGroup(group)}
                    aria-expanded={!collapsed}
                    className="mb-1 flex w-full items-center gap-1 rounded px-1 font-mono text-[10px] font-bold uppercase tracking-wider text-[var(--fg-muted)] hover:text-[var(--fg-primary)] focus-visible:outline focus-visible:outline-1 focus-visible:outline-[var(--accent)]"
                  >
                    {collapsed ? (
                      <ChevronRight aria-hidden className="h-3 w-3" />
                    ) : (
                      <ChevronDown aria-hidden className="h-3 w-3" />
                    )}
                    <span>{group}</span>
                    <span className="ml-auto opacity-60">{cmds.length}</span>
                  </button>

                  {!collapsed && (
                    <ul className="flex flex-col gap-1">
                      {cmds.map((cmd) => {
                        const badge = riskBadge(cmd.risk);
                        const label = cmd.path.join(" ");
                        const blockedByMtls = !adminApiConfigured && needsAdminApi(cmd);
                        return (
                          <li key={cmd.actionId || label}>
                            <button
                              type="button"
                              onClick={() => onSelectTemplate(buildCommandTemplate(cmd))}
                              className={cn(
                                "flex w-full flex-col gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1.5 text-left transition-colors hover:border-[var(--accent-border)] focus-visible:border-[var(--accent)] focus-visible:outline-none",
                                (!cmd.gatewayImplemented || blockedByMtls) && "opacity-60",
                              )}
                              title={cmd.usage || cmd.about}
                            >
                              <span className="flex items-center justify-between gap-1">
                                <span className="truncate font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                                  {label}
                                </span>
                                <span
                                  className="shrink-0 rounded px-1 py-0.5 font-mono text-[8.5px] font-bold"
                                  style={{ background: badge.bg, color: badge.fg }}
                                >
                                  {badge.label}
                                </span>
                              </span>
                              <span className="truncate text-[10px] text-[var(--fg-muted)]">
                                {cmd.about}
                              </span>
                              {(blockedByMtls || !cmd.gatewayImplemented) && (
                                <span className="font-mono text-[9px] text-[var(--status-warning)]">
                                  {blockedByMtls ? t.cli.needsMtls : t.cli.gatewayPending}
                                </span>
                              )}
                            </button>
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </ScrollArea>
    </PerimeterFrame>
  );
}
