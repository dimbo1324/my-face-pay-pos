import { PIPELINE_EDGES, PIPELINE_NODES } from "../../domain/pipelineModel.ts";
import type { PipelineEdgeSpec } from "../../domain/pipelineModel.ts";
import type { PipelineNodeId } from "../../domain/types.ts";

const SVG_NS = "http://www.w3.org/2000/svg";
const HOP_DURATION_MS = 440;
const PULSE_DURATION_MS = 850;
const ELBOW_RADIUS = 10;
const FALLBACK_PATH_LENGTH_PX = 120;
const SAME_ROW_TOLERANCE_PX = 48;
const SAME_COL_TOLERANCE_PX = 40;
const EDGE_START_OFFSET_PX = 4;
const EDGE_END_OFFSET_PX = 6;
const VERTICAL_OVERLAP_TOLERANCE_PX = 8;
const PILL_MIN_WIDTH_PX = 44;
const PILL_CHAR_WIDTH_PX = 5.6;
const PILL_HORIZONTAL_PADDING_PX = 10;
const PILL_HEIGHT_PX = 18;
const PILL_CORNER_RADIUS_PX = 9;
const COMET_HALO_RADIUS_PX = 11;
const DEFAULT_COMET_RADIUS_PX = 4;
const COMET_TRAIL_OFFSETS = [0.1, 0.05, 0] as const;
const COMET_RADII = [2.6, 3.8, 5.2] as const;
const COMET_OPACITIES = [0.28, 0.55, 1] as const;

export type EdgeVisualStatus = "idle" | "active" | "warn" | "error";

interface EdgeGeometry {
  readonly d: string;
  readonly labelX: number;
  readonly labelY: number;
}

interface ComputedEdge {
  readonly id: string;
  readonly from: PipelineNodeId;
  readonly to: PipelineNodeId;
  readonly pathEl: SVGPathElement;
  readonly pillRectEl: SVGRectElement;
  readonly pillTextEl: SVGTextElement;
  readonly length: number;
}

interface HopSegment {
  readonly from: PipelineNodeId;
  readonly to: PipelineNodeId;
  readonly edgeId: string;
  readonly startTime: number;
  readonly endTime: number;
  readonly isFailure: boolean;
}

const NODE_INDEX_BY_ID: ReadonlyMap<PipelineNodeId, number> = new Map(
  PIPELINE_NODES.map((node, index) => [node.id, index]),
);

function expandToSerpentineEdges(
  nodeSequence: readonly PipelineNodeId[],
): readonly PipelineEdgeSpec[] {
  const indices: number[] = [];
  for (const nodeId of nodeSequence) {
    const idx = NODE_INDEX_BY_ID.get(nodeId);
    if (idx !== undefined && indices[indices.length - 1] !== idx) {
      indices.push(idx);
    }
  }

  if (indices.length < 2) {
    return PIPELINE_EDGES;
  }

  const visitedEdgeIndices = new Set<number>();
  const orderedEdges: PipelineEdgeSpec[] = [];

  for (let i = 0; i < indices.length - 1; i += 1) {
    const fromIdx = indices[i];
    const toIdx = indices[i + 1];
    if (fromIdx === undefined || toIdx === undefined || toIdx <= fromIdx) {
      continue;
    }

    for (let step = fromIdx; step < toIdx; step += 1) {
      if (visitedEdgeIndices.has(step)) {
        continue;
      }
      const edge = PIPELINE_EDGES[step];
      if (edge !== undefined) {
        visitedEdgeIndices.add(step);
        orderedEdges.push(edge);
      }
    }
  }

  if (orderedEdges.length > 0) {
    return orderedEdges;
  }

  const maxIdx = Math.max(...indices);
  if (maxIdx > 0) {
    return PIPELINE_EDGES.slice(0, maxIdx);
  }

  return PIPELINE_EDGES;
}

function markerUrlForStatus(status: EdgeVisualStatus): string {
  switch (status) {
    case "error":
      return "url(#pipeline-arrow-error)";
    case "warn":
      return "url(#pipeline-arrow-warn)";
    case "active":
      return "url(#pipeline-arrow-active)";
    case "idle":
      return "url(#pipeline-arrow)";
  }
}

export class PipelineCanvas {
  readonly #canvasEl: HTMLElement;
  readonly #svgEl: SVGSVGElement;
  readonly #onStateChange: ((animating: boolean) => void) | undefined;

  #edgesLayer: SVGGElement | null = null;
  #labelsLayer: SVGGElement | null = null;
  #particlesLayer: SVGGElement | null = null;
  #resizeObserver: ResizeObserver | null = null;
  #computedEdges = new Map<string, ComputedEdge>();
  #rafId: number | null = null;
  #pulseTimers = new Map<PipelineNodeId, ReturnType<typeof setTimeout>>();
  #animating = false;
  #destroyed = false;
  #windowResizeHandler: (() => void) | null = null;

  public constructor(
    canvasEl: HTMLElement,
    svgEl: SVGSVGElement,
    onStateChange?: (animating: boolean) => void,
  ) {
    this.#canvasEl = canvasEl;
    this.#svgEl = svgEl;
    this.#onStateChange = onStateChange;
    this.#initSvgLayers();
    this.#observeResize();
    this.recompute();
  }

  public get isAnimating(): boolean {
    return this.#animating;
  }

  public recompute(): void {
    if (this.#destroyed || this.#edgesLayer === null || this.#labelsLayer === null) {
      return;
    }

    const canvasRect = this.#canvasEl.getBoundingClientRect();
    if (canvasRect.width <= 0 || canvasRect.height <= 0) {
      return;
    }

    this.#svgEl.setAttribute("viewBox", `0 0 ${canvasRect.width} ${canvasRect.height}`);
    this.#svgEl.setAttribute("width", String(canvasRect.width));
    this.#svgEl.setAttribute("height", String(canvasRect.height));

    const prevEdgeState = new Map<
      string,
      {
        readonly pathClass: string;
        readonly markerEnd: string;
        readonly pillClass: string;
        readonly textClass: string;
      }
    >();
    for (const [id, edge] of this.#computedEdges) {
      prevEdgeState.set(id, {
        pathClass: edge.pathEl.getAttribute("class") ?? "pipeline-edge",
        markerEnd: edge.pathEl.getAttribute("marker-end") ?? "url(#pipeline-arrow)",
        pillClass: edge.pillRectEl.getAttribute("class") ?? "pipeline-edge-pill",
        textClass: edge.pillTextEl.getAttribute("class") ?? "pipeline-edge-text",
      });
    }

    this.#edgesLayer.innerHTML = "";
    this.#labelsLayer.innerHTML = "";
    this.#computedEdges.clear();

    for (const edge of PIPELINE_EDGES) {
      const fromCard = this.#findCard(edge.from);
      const toCard = this.#findCard(edge.to);
      if (fromCard === null || toCard === null) {
        continue;
      }

      const geometry = this.#buildEdgeGeometry(
        fromCard.getBoundingClientRect(),
        toCard.getBoundingClientRect(),
        canvasRect,
      );

      const prev = prevEdgeState.get(edge.id);

      const pathEl = document.createElementNS(SVG_NS, "path");
      pathEl.setAttribute("d", geometry.d);
      pathEl.setAttribute("class", prev?.pathClass ?? "pipeline-edge");
      pathEl.setAttribute("marker-end", prev?.markerEnd ?? "url(#pipeline-arrow)");
      pathEl.dataset["edgeId"] = edge.id;
      this.#edgesLayer.appendChild(pathEl);

      const pill = this.#createProtocolPill(
        edge,
        geometry.labelX,
        geometry.labelY,
        prev?.pillClass ?? "pipeline-edge-pill",
        prev?.textClass ?? "pipeline-edge-text",
      );
      this.#labelsLayer.appendChild(pill.groupEl);

      let length = 0;
      try {
        length = pathEl.getTotalLength();
      } catch {
        length = FALLBACK_PATH_LENGTH_PX;
      }

      this.#computedEdges.set(edge.id, {
        id: edge.id,
        from: edge.from,
        to: edge.to,
        pathEl,
        pillRectEl: pill.rectEl,
        pillTextEl: pill.textEl,
        length,
      });
    }
  }

  public setStaticHighlight(
    visitedNodes: readonly PipelineNodeId[],
    status: "ok" | "warn" | "error",
  ): void {
    this.#clearVisualStates();

    const edges = expandToSerpentineEdges(visitedNodes);
    const visitedSet = new Set<PipelineNodeId>(visitedNodes);
    for (const edge of edges) {
      visitedSet.add(edge.from);
      visitedSet.add(edge.to);
    }

    const lastNode = edges[edges.length - 1]?.to ?? visitedNodes[visitedNodes.length - 1];

    for (const node of PIPELINE_NODES) {
      const card = this.#findCard(node.id);
      if (card === null) {
        continue;
      }
      if (visitedSet.has(node.id)) {
        if (node.id === lastNode && status === "error") {
          card.classList.add("is-error");
        } else if (node.id === lastNode && status === "warn") {
          card.classList.add("is-warn");
        } else {
          card.classList.add("is-active");
        }
      }
    }

    for (let index = 0; index < edges.length; index += 1) {
      const spec = edges[index];
      if (spec === undefined) {
        continue;
      }

      const computed = this.#computedEdges.get(spec.id);
      if (computed === undefined) {
        continue;
      }

      const isLastEdge = index === edges.length - 1;
      const edgeStatus: EdgeVisualStatus =
        isLastEdge && status === "error"
          ? "error"
          : isLastEdge && status === "warn"
            ? "warn"
            : "active";

      this.#applyEdgeStatus(computed, edgeStatus);
    }
  }

  public animateFlow(
    nodeSequence: readonly PipelineNodeId[],
    outcomeStatus: "ok" | "warn" | "error" = "ok",
  ): void {
    if (this.#destroyed) {
      return;
    }

    this.stopAnimation();
    this.recompute();
    this.#clearVisualStates();

    const edgesToAnimate = expandToSerpentineEdges(nodeSequence);
    if (edgesToAnimate.length === 0) {
      return;
    }

    const now = performance.now();
    const segments: HopSegment[] = edgesToAnimate.map((edge, index) => {
      const startTime = now + index * HOP_DURATION_MS;
      const isLast = index === edgesToAnimate.length - 1;
      return {
        from: edge.from,
        to: edge.to,
        edgeId: edge.id,
        startTime,
        endTime: startTime + HOP_DURATION_MS,
        isFailure: isLast && (outcomeStatus === "error" || outcomeStatus === "warn"),
      };
    });

    const firstSegment = segments[0];
    if (firstSegment !== undefined) {
      this.#pulseNode(firstSegment.from, "active");
    }

    this.#setAnimating(true);
    const pulsedTargets = new Set<string>();

    const step = (timestamp: number): void => {
      if (this.#destroyed || !this.#animating || this.#particlesLayer === null) {
        return;
      }

      this.#particlesLayer.innerHTML = "";
      let allFinished = true;

      for (const segment of segments) {
        const edge = this.#computedEdges.get(segment.edgeId);
        if (edge === undefined) {
          continue;
        }

        if (timestamp < segment.startTime) {
          allFinished = false;
          continue;
        }

        const progress = Math.min(1, (timestamp - segment.startTime) / HOP_DURATION_MS);
        const edgeStatus: EdgeVisualStatus = segment.isFailure
          ? outcomeStatus === "error"
            ? "error"
            : "warn"
          : "active";

        this.#applyEdgeStatus(edge, edgeStatus);

        if (progress < 1) {
          allFinished = false;
          this.#renderCometOnPath(edge.pathEl, edge.length, progress);
        } else {
          const pulseKey = `${segment.startTime}:${segment.to}`;
          if (!pulsedTargets.has(pulseKey)) {
            pulsedTargets.add(pulseKey);
            this.#pulseNode(segment.to, edgeStatus);
          }
        }
      }

      if (allFinished) {
        this.#particlesLayer.innerHTML = "";
        this.#rafId = null;
        this.#setAnimating(false);
        return;
      }

      this.#rafId = requestAnimationFrame(step);
    };

    this.#rafId = requestAnimationFrame(step);
  }

  public stopAnimation(): void {
    if (this.#rafId !== null) {
      cancelAnimationFrame(this.#rafId);
      this.#rafId = null;
    }

    if (this.#particlesLayer !== null) {
      this.#particlesLayer.innerHTML = "";
    }

    this.#setAnimating(false);
  }

  public destroy(): void {
    this.#destroyed = true;
    this.stopAnimation();

    for (const timer of this.#pulseTimers.values()) {
      clearTimeout(timer);
    }
    this.#pulseTimers.clear();

    if (this.#resizeObserver !== null) {
      this.#resizeObserver.disconnect();
      this.#resizeObserver = null;
    }

    if (this.#windowResizeHandler !== null) {
      window.removeEventListener("resize", this.#windowResizeHandler);
      this.#windowResizeHandler = null;
    }
  }

  #initSvgLayers(): void {
    this.#svgEl.innerHTML = `
      <defs>
        <marker
          id="pipeline-arrow"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6"
          markerHeight="6"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--pipeline-connector)"></path>
        </marker>
        <marker
          id="pipeline-arrow-active"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6.5"
          markerHeight="6.5"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--pipeline-connector-active)"></path>
        </marker>
        <marker
          id="pipeline-arrow-warn"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6.5"
          markerHeight="6.5"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--amber)"></path>
        </marker>
        <marker
          id="pipeline-arrow-error"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6.5"
          markerHeight="6.5"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--rose)"></path>
        </marker>
      </defs>
    `;

    this.#edgesLayer = document.createElementNS(SVG_NS, "g");
    this.#edgesLayer.setAttribute("class", "pipeline-edges-layer");
    this.#labelsLayer = document.createElementNS(SVG_NS, "g");
    this.#labelsLayer.setAttribute("class", "pipeline-labels-layer");
    this.#particlesLayer = document.createElementNS(SVG_NS, "g");
    this.#particlesLayer.setAttribute("class", "pipeline-particles-layer");

    this.#svgEl.appendChild(this.#edgesLayer);
    this.#svgEl.appendChild(this.#labelsLayer);
    this.#svgEl.appendChild(this.#particlesLayer);
  }

  #observeResize(): void {
    if (typeof ResizeObserver !== "undefined") {
      this.#resizeObserver = new ResizeObserver(() => {
        this.recompute();
      });
      this.#resizeObserver.observe(this.#canvasEl);
    }

    this.#windowResizeHandler = (): void => {
      this.recompute();
    };
    window.addEventListener("resize", this.#windowResizeHandler);
  }

  #findCard(nodeId: PipelineNodeId): HTMLElement | null {
    return this.#canvasEl.querySelector<HTMLElement>(`.pipeline-card[data-node-id="${nodeId}"]`);
  }

  #buildEdgeGeometry(
    fromRect: DOMRect,
    toRect: DOMRect,
    canvasRect: DOMRect,
  ): EdgeGeometry {
    const fLeft = fromRect.left - canvasRect.left;
    const fRight = fromRect.right - canvasRect.left;
    const fTop = fromRect.top - canvasRect.top;
    const fBottom = fromRect.bottom - canvasRect.top;
    const fMidX = (fLeft + fRight) / 2;
    const fMidY = (fTop + fBottom) / 2;

    const tLeft = toRect.left - canvasRect.left;
    const tRight = toRect.right - canvasRect.left;
    const tTop = toRect.top - canvasRect.top;
    const tBottom = toRect.bottom - canvasRect.top;
    const tMidX = (tLeft + tRight) / 2;
    const tMidY = (tTop + tBottom) / 2;

    const sameRow = Math.abs(fMidY - tMidY) < SAME_ROW_TOLERANCE_PX;
    const sameCol = Math.abs(fMidX - tMidX) < SAME_COL_TOLERANCE_PX;

    if (sameRow && tLeft > fRight) {
      const x1 = fRight + EDGE_START_OFFSET_PX;
      const x2 = tLeft - EDGE_END_OFFSET_PX;
      const y = (fMidY + tMidY) / 2;
      return {
        d: `M ${x1.toFixed(1)} ${y.toFixed(1)} L ${x2.toFixed(1)} ${y.toFixed(1)}`,
        labelX: (x1 + x2) / 2,
        labelY: y,
      };
    }

    if (sameRow && fLeft > tRight) {
      const x1 = fLeft - EDGE_START_OFFSET_PX;
      const x2 = tRight + EDGE_END_OFFSET_PX;
      const y = (fMidY + tMidY) / 2;
      return {
        d: `M ${x1.toFixed(1)} ${y.toFixed(1)} L ${x2.toFixed(1)} ${y.toFixed(1)}`,
        labelX: (x1 + x2) / 2,
        labelY: y,
      };
    }

    if (sameCol && tTop > fBottom) {
      const x = (fMidX + tMidX) / 2;
      const y1 = fBottom + EDGE_START_OFFSET_PX;
      const y2 = tTop - EDGE_END_OFFSET_PX;
      return {
        d: `M ${x.toFixed(1)} ${y1.toFixed(1)} L ${x.toFixed(1)} ${y2.toFixed(1)}`,
        labelX: x,
        labelY: (y1 + y2) / 2,
      };
    }

    if (sameCol && fTop > tBottom) {
      const x = (fMidX + tMidX) / 2;
      const y1 = fTop - EDGE_START_OFFSET_PX;
      const y2 = tBottom + EDGE_END_OFFSET_PX;
      return {
        d: `M ${x.toFixed(1)} ${y1.toFixed(1)} L ${x.toFixed(1)} ${y2.toFixed(1)}`,
        labelX: x,
        labelY: (y1 + y2) / 2,
      };
    }

    const goingDown = tTop >= fBottom - VERTICAL_OVERLAP_TOLERANCE_PX;
    const x1 = fMidX;
    const y1 = goingDown ? fBottom + EDGE_START_OFFSET_PX : fTop - EDGE_START_OFFSET_PX;
    const x2 = tMidX;
    const y2 = goingDown ? tTop - EDGE_END_OFFSET_PX : tBottom + EDGE_END_OFFSET_PX;
    const midY = (y1 + y2) / 2;
    const dx = x2 - x1;
    const signX = dx >= 0 ? 1 : -1;
    const signY = goingDown ? 1 : -1;
    const r = Math.max(
      0,
      Math.min(
        ELBOW_RADIUS,
        Math.abs(dx) / 2,
        Math.abs(midY - y1),
        Math.abs(y2 - midY),
      ),
    );

    const d = [
      `M ${x1.toFixed(1)} ${y1.toFixed(1)}`,
      `L ${x1.toFixed(1)} ${(midY - signY * r).toFixed(1)}`,
      `Q ${x1.toFixed(1)} ${midY.toFixed(1)} ${(x1 + signX * r).toFixed(1)} ${midY.toFixed(1)}`,
      `L ${(x2 - signX * r).toFixed(1)} ${midY.toFixed(1)}`,
      `Q ${x2.toFixed(1)} ${midY.toFixed(1)} ${x2.toFixed(1)} ${(midY + signY * r).toFixed(1)}`,
      `L ${x2.toFixed(1)} ${y2.toFixed(1)}`,
    ].join(" ");

    return {
      d,
      labelX: (x1 + x2) / 2,
      labelY: midY,
    };
  }

  #createProtocolPill(
    edge: PipelineEdgeSpec,
    cx: number,
    cy: number,
    pillClass: string,
    textClass: string,
  ): {
    readonly groupEl: SVGGElement;
    readonly rectEl: SVGRectElement;
    readonly textEl: SVGTextElement;
  } {
    const groupEl = document.createElementNS(SVG_NS, "g");
    groupEl.setAttribute("class", "pipeline-edge-label");
    groupEl.dataset["edgeId"] = edge.id;

    const pillWidth = Math.max(
      PILL_MIN_WIDTH_PX,
      Math.round(edge.protocol.length * PILL_CHAR_WIDTH_PX + PILL_HORIZONTAL_PADDING_PX),
    );
    const pillHeight = PILL_HEIGHT_PX;

    const rectEl = document.createElementNS(SVG_NS, "rect");
    rectEl.setAttribute("class", pillClass);
    rectEl.setAttribute("x", (cx - pillWidth / 2).toFixed(1));
    rectEl.setAttribute("y", (cy - pillHeight / 2).toFixed(1));
    rectEl.setAttribute("width", String(pillWidth));
    rectEl.setAttribute("height", String(pillHeight));
    rectEl.setAttribute("rx", String(PILL_CORNER_RADIUS_PX));

    const textEl = document.createElementNS(SVG_NS, "text");
    textEl.setAttribute("class", textClass);
    textEl.setAttribute("x", cx.toFixed(1));
    textEl.setAttribute("y", cy.toFixed(1));
    textEl.textContent = edge.protocol;

    groupEl.appendChild(rectEl);
    groupEl.appendChild(textEl);
    return { groupEl, rectEl, textEl };
  }

  #applyEdgeStatus(edge: ComputedEdge, status: EdgeVisualStatus): void {
    edge.pathEl.classList.remove("is-active", "is-warn", "is-error");
    edge.pillRectEl.classList.remove("is-active", "is-warn", "is-error");
    edge.pillTextEl.classList.remove("is-active", "is-warn", "is-error");

    if (status === "active") {
      edge.pathEl.classList.add("is-active");
      edge.pillRectEl.classList.add("is-active");
      edge.pillTextEl.classList.add("is-active");
    } else if (status === "warn") {
      edge.pathEl.classList.add("is-warn");
      edge.pillRectEl.classList.add("is-warn");
      edge.pillTextEl.classList.add("is-warn");
    } else if (status === "error") {
      edge.pathEl.classList.add("is-error");
      edge.pillRectEl.classList.add("is-error");
      edge.pillTextEl.classList.add("is-error");
    }

    edge.pathEl.setAttribute("marker-end", markerUrlForStatus(status));
  }

  #renderCometOnPath(pathEl: SVGPathElement, totalLength: number, progress: number): void {
    if (this.#particlesLayer === null || totalLength <= 0) {
      return;
    }

    for (let index = 0; index < COMET_TRAIL_OFFSETS.length; index += 1) {
      const offset = COMET_TRAIL_OFFSETS[index] ?? 0;
      const sampleT = Math.max(0, Math.min(1, progress - offset));
      const point = pathEl.getPointAtLength(sampleT * totalLength);

      if (index === COMET_TRAIL_OFFSETS.length - 1) {
        const halo = document.createElementNS(SVG_NS, "circle");
        halo.setAttribute("cx", point.x.toFixed(1));
        halo.setAttribute("cy", point.y.toFixed(1));
        halo.setAttribute("r", String(COMET_HALO_RADIUS_PX));
        halo.setAttribute("class", "pipeline-particle-halo");
        this.#particlesLayer.appendChild(halo);
      }

      const dot = document.createElementNS(SVG_NS, "circle");
      dot.setAttribute("cx", point.x.toFixed(1));
      dot.setAttribute("cy", point.y.toFixed(1));
      dot.setAttribute("r", String(COMET_RADII[index] ?? DEFAULT_COMET_RADIUS_PX));
      dot.setAttribute("opacity", String(COMET_OPACITIES[index] ?? 1));
      dot.setAttribute("class", "pipeline-particle");
      this.#particlesLayer.appendChild(dot);
    }
  }

  #pulseNode(nodeId: PipelineNodeId, tone: EdgeVisualStatus): void {
    const card = this.#findCard(nodeId);
    if (card === null) {
      return;
    }

    card.classList.remove("is-pulse");
    if (tone === "error") {
      card.classList.add("is-error");
    } else if (tone === "warn") {
      card.classList.add("is-warn");
    } else {
      card.classList.add("is-active");
    }

    void card.offsetWidth;
    card.classList.add("is-pulse");

    const prevTimer = this.#pulseTimers.get(nodeId);
    if (prevTimer !== undefined) {
      clearTimeout(prevTimer);
    }

    const timer = setTimeout(() => {
      card.classList.remove("is-pulse");
      this.#pulseTimers.delete(nodeId);
    }, PULSE_DURATION_MS);
    this.#pulseTimers.set(nodeId, timer);
  }

  #clearVisualStates(): void {
    for (const edge of this.#computedEdges.values()) {
      this.#applyEdgeStatus(edge, "idle");
    }

    for (const node of PIPELINE_NODES) {
      const card = this.#findCard(node.id);
      card?.classList.remove("is-active", "is-pulse", "is-warn", "is-error");
    }
  }

  #setAnimating(next: boolean): void {
    if (this.#animating !== next) {
      this.#animating = next;
      this.#onStateChange?.(next);
    }
  }
}
