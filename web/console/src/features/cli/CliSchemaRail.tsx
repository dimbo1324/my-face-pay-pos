import { ChevronDown, ChevronRight } from "lucide-react";
import { useState } from "react";
import type { CliCommandSchema } from "@/api/types";
import { cn } from "@/shared/lib/cn";
import { buildCommandTemplate } from "./cliHelpers";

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
  groupedCommands: ReadonlyArray<readonly [string, CliCommandSchema[]]>;
  totalCommands: number;
  onSelectTemplate: (template: string) => void;
}

export function CliSchemaRail({
  groupedCommands,
  totalCommands,
  onSelectTemplate,
}: CliSchemaRailProps) {
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(() => new Set());

  const toggleGroup = (group: string) => {
    setCollapsedGroups((prev) => {
      const next = new Set(prev);
      if (next.has(group)) next.delete(group);
      else next.add(group);
      return next;
    });
  };

  return (
    <aside className="flex w-[248px] shrink-0 flex-col overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)]">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
        <span className="font-mono text-[10.5px] font-bold uppercase tracking-wider text-[var(--fg-muted)]">
          cli/schema (clap)
        </span>
        <span className="font-mono text-[10px] text-[var(--fg-muted)]">{totalCommands} cmds</span>
      </div>

      <div className="scroll-box min-h-0 flex-1 overflow-y-auto p-2">
        {groupedCommands.length === 0 ? (
          <div className="p-3 text-center text-[11px] text-[var(--fg-muted)]">
            Awaiting /api/v1/cli/schema...
          </div>
        ) : (
          <div className="flex flex-col gap-2">
            {groupedCommands.map(([group, cmds]) => {
              const collapsed = collapsedGroups.has(group);
              return (
                <div key={group}>
                  <button
                    type="button"
                    onClick={() => toggleGroup(group)}
                    className="mb-1 flex w-full items-center gap-1 px-1 font-mono text-[10px] font-bold uppercase tracking-wider text-[var(--fg-muted)] hover:text-[var(--fg-primary)]"
                  >
                    {collapsed ? (
                      <ChevronRight className="h-3 w-3" />
                    ) : (
                      <ChevronDown className="h-3 w-3" />
                    )}
                    <span>{group}</span>
                    <span className="ml-auto opacity-60">{cmds.length}</span>
                  </button>

                  {!collapsed && (
                    <div className="flex flex-col gap-1">
                      {cmds.map((cmd) => {
                        const badge = riskBadge(cmd.risk);
                        const label = cmd.path.join(" ");
                        return (
                          <button
                            key={cmd.actionId || label}
                            type="button"
                            onClick={() => onSelectTemplate(buildCommandTemplate(cmd))}
                            className={cn(
                              "flex flex-col gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1.5 text-left transition-colors hover:border-[var(--accent-border)]",
                              !cmd.gatewayImplemented && "opacity-55",
                            )}
                            title={cmd.about}
                          >
                            <div className="flex items-center justify-between gap-1">
                              <span className="truncate font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                                {label}
                              </span>
                              <span
                                className="shrink-0 rounded px-1 py-0.5 font-mono text-[8.5px] font-bold"
                                style={{ background: badge.bg, color: badge.fg }}
                              >
                                {badge.label}
                              </span>
                            </div>
                            <span className="truncate text-[10px] text-[var(--fg-muted)]">
                              {cmd.about}
                            </span>
                            {!cmd.gatewayImplemented && (
                              <span className="font-mono text-[9px] text-[var(--status-warning)]">
                                gateway pending
                              </span>
                            )}
                          </button>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </aside>
  );
}
