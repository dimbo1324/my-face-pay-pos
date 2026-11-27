import { Handle, type Node, type NodeProps, Position } from "@xyflow/react";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/controls";
import { NODE_WIDTH, nodeStatusColor } from "./pipelineGraph";

export interface PipelineNodeData extends Record<string, unknown> {
  nodeId: string;
  label: string;
  role: string;
  status: string;
  requests: number;
  avgMs: number;
  p90Ms: number;
  errors: number;
  warns: number;
  activePulse: boolean;
  openLabel: string;
  requestsLabel: string;
  onSelect: (service: string) => void;
}

export type PipelineFlowNode = Node<PipelineNodeData, "pipelineNode">;

const HANDLE_CLASS = "!h-2 !w-2 !border-[var(--accent)] !bg-[var(--bg-card)]";

export function PipelineNodeCard({ data }: NodeProps<PipelineFlowNode>) {
  const dot = nodeStatusColor(data.status);

  return (
    <button
      type="button"
      data-testid={`pipeline-node-${data.nodeId}`}
      onClick={() => data.onSelect(data.nodeId)}
      aria-label={`${data.openLabel}: ${data.label}`}
      title={`${data.label} — ${data.role}`}
      style={{ width: NODE_WIDTH }}
      className={cn(
        "relative flex flex-col rounded-xl border bg-[var(--bg-card)] px-3 py-2.5 text-left shadow-md transition-colors hover:border-[var(--accent-border)]",
        FOCUS_RING,
        data.activePulse
          ? "border-[var(--accent)] ring-2 ring-[var(--accent-glow)]"
          : "border-[var(--border-default)]",
      )}
    >
      <Handle id="in-left" type="target" position={Position.Left} className={HANDLE_CLASS} />
      <Handle id="in-top" type="target" position={Position.Top} className={HANDLE_CLASS} />
      <Handle id="in-right" type="target" position={Position.Right} className={HANDLE_CLASS} />

      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-start gap-1.5">
          <span
            className={cn(
              "mt-1 h-2.5 w-2.5 shrink-0 rounded-full",
              data.activePulse && "pulse-dot",
            )}
            style={{ backgroundColor: dot }}
            aria-hidden="true"
          />
          <span className="font-mono text-[12px] leading-tight font-bold text-[var(--fg-primary)]">
            {data.label}
          </span>
        </div>
        <span className="shrink-0 font-mono text-[9.5px] text-[var(--fg-muted)] tabular-nums">
          {data.requests} {data.requestsLabel}
        </span>
      </div>

      <span className="mt-1 line-clamp-2 text-[10.5px] leading-snug text-[var(--fg-secondary)]">
        {data.role}
      </span>

      <div className="mt-2 flex items-center justify-between border-t border-[var(--border-subtle)] pt-1.5 font-mono text-[9.5px]">
        <span className="text-[var(--fg-secondary)] tabular-nums">
          avg {Math.round(data.avgMs)}ms · p90 {Math.round(data.p90Ms)}ms
        </span>
        <span className="flex items-center gap-1">
          {data.errors > 0 && (
            <span className="rounded bg-[var(--status-danger-bg)] px-1 font-bold text-[var(--status-danger)]">
              {data.errors}E
            </span>
          )}
          {data.warns > 0 && (
            <span className="rounded bg-[var(--status-warning-bg)] px-1 font-bold text-[var(--status-warning)]">
              {data.warns}W
            </span>
          )}
        </span>
      </div>

      <Handle id="out-right" type="source" position={Position.Right} className={HANDLE_CLASS} />
      <Handle id="out-bottom" type="source" position={Position.Bottom} className={HANDLE_CLASS} />
      <Handle id="out-left" type="source" position={Position.Left} className={HANDLE_CLASS} />
    </button>
  );
}
