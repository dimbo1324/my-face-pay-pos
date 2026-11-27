import { describe, expect, it } from "vitest";
import type { TopologyGraph } from "@/api/types";
import { makeHop, makeTrace, must } from "@/test/fixtures";
import {
  activeHopNode,
  buildPipelineEdges,
  buildPipelineNodes,
  COLUMN_GAP,
  cellPosition,
  MAX_EDGE_LABEL_LENGTH,
  NODE_HEIGHT,
  NODE_WIDTH,
  nextHopIndex,
  nodeStatusColor,
  PIPELINE_LINKS,
  PIPELINE_NODES,
  pickHandles,
  pipelineLinks,
  ROW_GAP,
  shortProtocolLabel,
} from "./pipelineGraph";

function overlaps(a: { x: number; y: number }, b: { x: number; y: number }): boolean {
  return (
    a.x < b.x + NODE_WIDTH &&
    b.x < a.x + NODE_WIDTH &&
    a.y < b.y + NODE_HEIGHT &&
    b.y < a.y + NODE_HEIGHT
  );
}

describe("layout", () => {
  it("places all nine services on distinct, non-overlapping cells", () => {
    const nodes = buildPipelineNodes(null);
    expect(nodes).toHaveLength(9);
    for (let i = 0; i < nodes.length; i += 1) {
      for (let j = i + 1; j < nodes.length; j += 1) {
        expect(overlaps(must(nodes[i]).position, must(nodes[j]).position)).toBe(false);
      }
    }
  });

  it("leaves room between columns and rows for edge labels", () => {
    expect(COLUMN_GAP).toBeGreaterThanOrEqual(70);
    expect(ROW_GAP).toBeGreaterThanOrEqual(70);
    expect(cellPosition({ column: 2, row: 1 })).toEqual({
      x: 2 * (NODE_WIDTH + COLUMN_GAP),
      y: NODE_HEIGHT + ROW_GAP,
    });
  });

  it("never routes an edge through another node's cell", () => {
    const cells = new Map(PIPELINE_NODES.map((n) => [n.id, n.cell]));
    for (const link of PIPELINE_LINKS) {
      const a = must(cells.get(link.source));
      const b = must(cells.get(link.target));
      if (a.row === b.row) {
        const [lo, hi] = [Math.min(a.column, b.column), Math.max(a.column, b.column)];
        expect(hi - lo).toBe(1);
      }
      if (a.column === b.column) {
        expect(Math.abs(a.row - b.row)).toBe(1);
      }
    }
  });

  it("uses live labels and metrics from the topology", () => {
    const topology: TopologyGraph = {
      nodes: [
        {
          id: "gateway",
          label: "HTTPS mTLS Gateway",
          role: "REST",
          status: "healthy",
          requests_processed: 4,
          avg_latency_ms: 12,
          p90_latency_ms: 20,
          error_count: 1,
          warn_count: 2,
          last_seen_at: null,
        },
      ],
      links: [],
    };
    const gateway = buildPipelineNodes(topology).find((n) => n.id === "gateway");
    expect(gateway).toMatchObject({ label: "HTTPS mTLS Gateway", status: "healthy", requests: 4 });
    expect(buildPipelineNodes(topology).find((n) => n.id === "nats")?.status).toBe("idle");
  });
});

describe("pickHandles", () => {
  it("connects neighbours on a row sideways in the flow direction", () => {
    expect(pickHandles({ column: 0, row: 0 }, { column: 1, row: 0 })).toEqual({
      sourceHandle: "out-right",
      targetHandle: "in-left",
    });
    expect(pickHandles({ column: 3, row: 1 }, { column: 2, row: 1 })).toEqual({
      sourceHandle: "out-left",
      targetHandle: "in-right",
    });
  });

  it("goes down within a column and enters diagonal targets from the side", () => {
    expect(pickHandles({ column: 3, row: 0 }, { column: 3, row: 1 })).toEqual({
      sourceHandle: "out-bottom",
      targetHandle: "in-top",
    });
    expect(pickHandles({ column: 2, row: 1 }, { column: 3, row: 2 })).toEqual({
      sourceHandle: "out-bottom",
      targetHandle: "in-left",
    });
    expect(pickHandles({ column: 3, row: 1 }, { column: 2, row: 2 })).toEqual({
      sourceHandle: "out-bottom",
      targetHandle: "in-right",
    });
  });
});

describe("edges", () => {
  it("shortens protocol labels", () => {
    expect(shortProtocolLabel("HTTPS mTLS")).toBe("mTLS");
    expect(shortProtocolLabel("NATS JetStream")).toBe("JetStream");
    expect(shortProtocolLabel("NATS Protobuf")).toBe("Protobuf");
    expect(shortProtocolLabel("gRPC/HTTP Vector")).toBe("Vector");
    expect(shortProtocolLabel("SQL TLS")).toBe("SQL");
    expect(shortProtocolLabel("Custom Extraordinarylongname").length).toBeLessThanOrEqual(
      MAX_EDGE_LABEL_LENGTH,
    );
  });

  it("falls back to the static links without topology", () => {
    expect(pipelineLinks(null)).toEqual([...PIPELINE_LINKS]);
    expect(buildPipelineEdges(null, null)).toHaveLength(PIPELINE_LINKS.length);
  });

  it("ignores unknown, self and duplicate topology links", () => {
    const links = pipelineLinks({
      nodes: [],
      links: [
        {
          from: "gateway",
          to: "nats",
          protocol: "NATS",
          active_count: 0,
          total_count: 0,
          error_count: 0,
          last_latency_ms: null,
        },
        {
          from: "gateway",
          to: "nats",
          protocol: "NATS",
          active_count: 0,
          total_count: 0,
          error_count: 0,
          last_latency_ms: null,
        },
        {
          from: "gateway",
          to: "mystery",
          protocol: "x",
          active_count: 0,
          total_count: 0,
          error_count: 0,
          last_latency_ms: null,
        },
        {
          from: "nats",
          to: "nats",
          protocol: "x",
          active_count: 0,
          total_count: 0,
          error_count: 0,
          last_latency_ms: null,
        },
      ],
    });
    expect(links).toEqual([{ source: "gateway", target: "nats", protocol: "NATS" }]);
  });

  it("marks edges on the active trace", () => {
    const trace = makeTrace({
      hops: [makeHop({ node: "android-pos", service: "android-pos" }), makeHop()],
    });
    const edges = buildPipelineEdges(null, trace);
    expect(edges.find((e) => e.id === "e-android-pos-gateway")?.inTrace).toBe(true);
    expect(edges.find((e) => e.id === "e-gateway-nats")?.inTrace).toBe(false);
  });
});

describe("hop animation helpers", () => {
  it("cycles the hop index and resolves the node", () => {
    const trace = makeTrace({ hops: [makeHop({ node: "nats" }), makeHop({ node: "" })] });
    expect(nextHopIndex(0, 2)).toBe(1);
    expect(nextHopIndex(1, 2)).toBe(0);
    expect(nextHopIndex(0, 0)).toBe(-1);
    expect(activeHopNode(trace, 0)).toBe("nats");
    expect(activeHopNode(trace, 1)).toBe("gateway");
    expect(activeHopNode(trace, 5)).toBe("");
    expect(activeHopNode(null, 0)).toBe("");
  });

  it("maps node statuses to colours", () => {
    expect(nodeStatusColor("Healthy")).toBe("var(--status-success)");
    expect(nodeStatusColor("degraded")).toBe("var(--status-warning)");
    expect(nodeStatusColor("down")).toBe("var(--status-danger)");
    expect(nodeStatusColor("idle")).toBe("var(--fg-muted)");
  });
});
