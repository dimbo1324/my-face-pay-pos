import { escapeAttr, escapeHtml } from "../../core/Dom.ts";
import type { ProcessTrace, TraceEdge, TraceHop } from "../../domain/types.ts";
import type { I18nService } from "../../i18n/I18nService.ts";

function barToneForHop(status: string): "ok" | "warn" | "error" {
  const normalized = status.trim().toLowerCase();
  if (
    normalized.includes("error") ||
    normalized.includes("fail") ||
    normalized.includes("spoof") ||
    normalized.includes("decline") ||
    normalized.includes("reject") ||
    normalized.includes("blocked")
  ) {
    return "error";
  }
  if (normalized.includes("warn") || normalized.includes("ambiguous")) {
    return "warn";
  }
  return "ok";
}

function protocolForHop(
  hop: TraceHop,
  prevHop: TraceHop | undefined,
  edges: readonly TraceEdge[],
): string {
  if (prevHop !== undefined) {
    const matched = edges.find(
      (edge) =>
        (edge.from === prevHop.node && edge.to === hop.node) ||
        (edge.from === prevHop.service && edge.to === hop.service),
    );
    if (matched !== undefined && matched.protocol.trim().length > 0) {
      return matched.protocol;
    }
  }

  const incoming = edges.find((edge) => edge.to === hop.node || edge.to === hop.service);
  if (incoming !== undefined && incoming.protocol.trim().length > 0) {
    return incoming.protocol;
  }

  const nodeLower = `${hop.node} ${hop.service}`.toLowerCase();
  if (nodeLower.includes("gateway") || nodeLower.includes("android")) {
    return "HTTPS mTLS";
  }
  if (nodeLower.includes("qdrant") || nodeLower.includes("postgres") || nodeLower.includes("storage")) {
    return "Qdrant / SQL";
  }
  return "NATS JetStream";
}

function parseMillis(iso: string): number | null {
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

export class WaterfallRenderer {
  public static render(trace: ProcessTrace, i18n: I18nService): string {
    if (trace.hops.length === 0) {
      return `<p class="text-muted">${escapeHtml(i18n.t("pipeline.noHops"))}</p>`;
    }

    const traceStartMs = parseMillis(trace.started_at);
    const hopDurations = trace.hops.map((hop) =>
      hop.duration_ms !== null && Number.isFinite(hop.duration_ms) && hop.duration_ms > 0
        ? hop.duration_ms
        : 12,
    );
    const summedDuration = hopDurations.reduce((acc, value) => acc + value, 0);
    const totalSpanMs = Math.max(trace.total_duration_ms, summedDuration, 1);

    let cumulativeOffsetMs = 0;

    const rows = trace.hops.map((hop, index) => {
      const prevHop = index > 0 ? trace.hops[index - 1] : undefined;
      const durationMs = hopDurations[index] ?? 12;

      let offsetMs = cumulativeOffsetMs;
      const hopStartMs = parseMillis(hop.started_at);
      if (traceStartMs !== null && hopStartMs !== null && hopStartMs >= traceStartMs) {
        const computedOffset = hopStartMs - traceStartMs;
        if (computedOffset <= totalSpanMs) {
          offsetMs = computedOffset;
        }
      }

      cumulativeOffsetMs = Math.max(cumulativeOffsetMs + durationMs, offsetMs + durationMs);

      const leftPct = Math.max(0, Math.min(92, (offsetMs / totalSpanMs) * 100));
      const rawWidthPct = (durationMs / totalSpanMs) * 100;
      const widthPct = Math.max(4, Math.min(100 - leftPct, rawWidthPct));

      const tone = barToneForHop(hop.status);
      const protocol = protocolForHop(hop, prevHop, trace.edges);
      const durationLabel =
        hop.duration_ms !== null && Number.isFinite(hop.duration_ms)
          ? `${Math.round(hop.duration_ms)} ms`
          : `~${Math.round(durationMs)} ms`;
      const offsetLabel = `+${Math.round(offsetMs)} ms`;

      return `
        <div
          class="wf-item"
          data-action="filter-hop-service"
          data-service="${escapeAttr(hop.service)}"
          role="button"
          tabindex="0"
        >
          <div class="wf-item__head">
            <div class="wf-item__left">
              <span class="badge badge--neutral">#${index + 1}</span>
              <span class="wf-item__service">${escapeHtml(hop.service)}</span>
              <span class="badge badge--${tone}">${escapeHtml(hop.operation)}</span>
              <span class="wf-item__msg">${escapeHtml(hop.summary)}</span>
            </div>
            <div class="wf-item__right">
              <span class="wf-protocol">${escapeHtml(protocol)}</span>
              <span class="text-mono text-muted">${escapeHtml(offsetLabel)}</span>
              <span class="wf-duration">${escapeHtml(durationLabel)}</span>
            </div>
          </div>
          <div class="wf-track" aria-label="${escapeAttr(`${hop.service} ${durationLabel}`)}">
            <div
              class="wf-bar wf-bar--${tone}"
              style="left: ${leftPct.toFixed(2)}%; width: ${widthPct.toFixed(2)}%;"
            ></div>
          </div>
        </div>
      `;
    });

    return `<div class="waterfall">${rows.join("")}</div>`;
  }
}
