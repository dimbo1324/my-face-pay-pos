import { PIPELINE_EDGES, PIPELINE_NODES } from "../../domain/pipelineModel.ts";
import type { PipelineEdgeSpec } from "../../domain/pipelineModel.ts";
import type { PipelineNodeId } from "../../domain/types.ts";

const SVG_NS = "http://www.w3.org/2000/svg";
const HOP_DURATION_MS = 460;
const PULSE_DURATION_MS = 850;

export type EdgeVisualStatus = "idle" | "active" | "warn" | "error";

interface ComputedEdge {
  readonly id: string;
  readonly from: PipelineNodeId;
  readonly to: PipelineNodeId;
  readonly pathEl: SVGPathElement;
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

export class PipelineCanvas {
  readonly #canvasEl: HTMLElement;
  readonly #svgEl: SVGSVGElement;
  readonly #onStateChange: ((animating: boolean) => void) | undefined;

  #edgesLayer: SVGGElement | null = null;
  #particlesLayer: SVGGElement | null = null;
  #resizeObserver: ResizeObserver | null = null;
  #computedEdges = new Map<string, ComputedEdge>();
  #extraEdges: PipelineEdgeSpec[] = [];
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
    if (this.#destroyed || this.#edgesLayer === null) {
      return;
    }

    const canvasRect = this.#canvasEl.getBoundingClientRect();
    if (canvasRect.width <= 0 || canvasRect.height <= 0) {
      return;
    }

    this.#svgEl.setAttribute("viewBox", `0 0 ${canvasRect.width} ${canvasRect.height}`);
    this.#svgEl.setAttribute("width", String(canvasRect.width));
    this.#svgEl.setAttribute("height", String(canvasRect.height));

    const prevClasses = new Map<string, string>();
    for (const [id, edge] of this.#computedEdges) {
      prevClasses.set(id, edge.pathEl.getAttribute("class") ?? "pipeline-edge");
    }

    this.#edgesLayer.innerHTML = "";
    this.#computedEdges.clear();

    const allEdges = this.#getAllEdges();
    for (const edge of allEdges) {
      const fromCard = this.#findCard(edge.from);
      const toCard = this.#findCard(edge.to);
      if (fromCard === null || toCard === null) {
        continue;
      }

      const d = this.#buildEdgePath(
        fromCard.getBoundingClientRect(),
        toCard.getBoundingClientRect(),
        canvasRect,
        edge,
      );

      const pathEl = document.createElementNS(SVG_NS, "path");
      pathEl.setAttribute("d", d);
      pathEl.setAttribute("class", prevClasses.get(edge.id) ?? "pipeline-edge");
      pathEl.setAttribute("marker-end", "url(#pipeline-arrow)");
      pathEl.dataset["edgeId"] = edge.id;
      this.#edgesLayer.appendChild(pathEl);

      let length = 0;
      try {
        length = pathEl.getTotalLength();
      } catch {
        length = 120;
      }

      this.#computedEdges.set(edge.id, {
        id: edge.id,
        from: edge.from,
        to: edge.to,
        pathEl,
        length,
      });
    }
  }

  public setStaticHighlight(
    visitedNodes: readonly PipelineNodeId[],
    status: "ok" | "warn" | "error",
  ): void {
    this.#clearVisualStates();

    const visitedSet = new Set<PipelineNodeId>(visitedNodes);
    const lastNode = visitedNodes[visitedNodes.length - 1];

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

    for (let index = 0; index < visitedNodes.length - 1; index += 1) {
      const from = visitedNodes[index];
      const to = visitedNodes[index + 1];
      if (from === undefined || to === undefined) {
        continue;
      }

      const edge = this.#computedEdges.get(`${from}->${to}`);
      if (edge !== undefined) {
        const isLastEdge = index === visitedNodes.length - 2;
        const cls =
          isLastEdge && status === "error"
            ? "is-error"
            : isLastEdge && status === "warn"
              ? "is-warn"
              : "is-active";
        edge.pathEl.classList.add(cls);
        edge.pathEl.setAttribute("marker-end", "url(#pipeline-arrow-active)");
      }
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

    const sequence: readonly PipelineNodeId[] =
      nodeSequence.length >= 2 ? nodeSequence : PIPELINE_NODES.map((n) => n.id);

    this.#ensureExtraEdges(sequence);
    this.recompute();
    this.#clearVisualStates();

    const now = performance.now();
    const segments: HopSegment[] = [];

    for (let index = 0; index < sequence.length - 1; index += 1) {
      const from = sequence[index];
      const to = sequence[index + 1];
      if (from === undefined || to === undefined || from === to) {
        continue;
      }

      const edgeId = `${from}->${to}`;
      const startTime = now + segments.length * HOP_DURATION_MS;
      const isLast = index === sequence.length - 2;

      segments.push({
        from,
        to,
        edgeId,
        startTime,
        endTime: startTime + HOP_DURATION_MS,
        isFailure: isLast && (outcomeStatus === "error" || outcomeStatus === "warn"),
      });
    }

    if (segments.length === 0) {
      return;
    }

    const firstNode = sequence[0];
    if (firstNode !== undefined) {
      this.#pulseNode(firstNode, "active");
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

        if (progress < 1) {
          allFinished = false;
          edge.pathEl.classList.add(
            segment.isFailure
              ? outcomeStatus === "error"
                ? "is-error"
                : "is-warn"
              : "is-active",
          );
          edge.pathEl.setAttribute("marker-end", "url(#pipeline-arrow-active)");
          this.#renderCometOnPath(edge.pathEl, edge.length, progress);
        } else {
          edge.pathEl.classList.add(
            segment.isFailure
              ? outcomeStatus === "error"
                ? "is-error"
                : "is-warn"
              : "is-active",
          );
          edge.pathEl.setAttribute("marker-end", "url(#pipeline-arrow-active)");

          const pulseKey = `${segment.startTime}:${segment.to}`;
          if (!pulsedTargets.has(pulseKey)) {
            pulsedTargets.add(pulseKey);
            const nodeTone: EdgeVisualStatus = segment.isFailure
              ? outcomeStatus === "error"
                ? "error"
                : "warn"
              : "active";
            this.#pulseNode(segment.to, nodeTone);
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
      </defs>
    `;

    this.#edgesLayer = document.createElementNS(SVG_NS, "g");
    this.#edgesLayer.setAttribute("class", "pipeline-edges-layer");
    this.#particlesLayer = document.createElementNS(SVG_NS, "g");
    this.#particlesLayer.setAttribute("class", "pipeline-particles-layer");

    this.#svgEl.appendChild(this.#edgesLayer);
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

  #getAllEdges(): readonly PipelineEdgeSpec[] {
    if (this.#extraEdges.length === 0) {
      return PIPELINE_EDGES;
    }
    return [...PIPELINE_EDGES, ...this.#extraEdges];
  }

  #ensureExtraEdges(sequence: readonly PipelineNodeId[]): void {
    const known = new Set<string>(PIPELINE_EDGES.map((edge) => edge.id));
    const extras: PipelineEdgeSpec[] = [];

    for (let index = 0; index < sequence.length - 1; index += 1) {
      const from = sequence[index];
      const to = sequence[index + 1];
      if (from === undefined || to === undefined || from === to) {
        continue;
      }

      const id = `${from}->${to}`;
      if (!known.has(id)) {
        known.add(id);
        extras.push({ id, from, to, protocol: "NATS" });
      }
    }

    this.#extraEdges = extras;
  }

  #findCard(nodeId: PipelineNodeId): HTMLElement | null {
    return this.#canvasEl.querySelector<HTMLElement>(`.pipeline-card[data-node-id="${nodeId}"]`);
  }

  #buildEdgePath(
    fromRect: DOMRect,
    toRect: DOMRect,
    canvasRect: DOMRect,
    edge: PipelineEdgeSpec,
  ): string {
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

    const sameRow = Math.abs(fMidY - tMidY) < 48;
    const horizontalGap = tLeft - fRight;

    if (sameRow && horizontalGap > 4 && horizontalGap < fromRect.width * 0.75) {
      const x1 = fRight;
      const y1 = fMidY;
      const x2 = tLeft - 2;
      const y2 = tMidY;
      const ctrl = Math.max(16, (x2 - x1) * 0.48);
      return `M ${x1} ${y1} C ${x1 + ctrl} ${y1}, ${x2 - ctrl} ${y2}, ${x2} ${y2}`;
    }

    if (sameRow && Math.abs(tMidX - fMidX) >= fromRect.width * 1.2) {
      const x1 = fMidX;
      const x2 = tMidX;
      const archAbove = edge.from === "identity-service" && edge.to === "payment-adapter";
      if (archAbove) {
        const y1 = fTop;
        const y2 = tTop - 2;
        const lift = 28;
        return `M ${x1} ${y1} C ${x1} ${y1 - lift}, ${x2} ${y2 - lift}, ${x2} ${y2}`;
      }

      const y1 = fBottom;
      const y2 = tBottom + 2;
      const drop = 26;
      return `M ${x1} ${y1} C ${x1} ${y1 + drop}, ${x2} ${y2 + drop}, ${x2} ${y2}`;
    }

    if (sameRow && fLeft > tRight) {
      const x1 = fLeft;
      const y1 = fMidY;
      const x2 = tRight + 2;
      const y2 = tMidY;
      const ctrl = Math.max(16, (x1 - x2) * 0.48);
      return `M ${x1} ${y1} C ${x1 - ctrl} ${y1}, ${x2 + ctrl} ${y2}, ${x2} ${y2}`;
    }

    if (tTop >= fBottom - 8) {
      const x1 = fMidX;
      const y1 = fBottom;
      const x2 = tMidX;
      const y2 = tTop - 2;
      const midY = (y1 + y2) / 2;
      return `M ${x1} ${y1} C ${x1} ${midY}, ${x2} ${midY}, ${x2} ${y2}`;
    }

    const x1 = fMidX;
    const y1 = fTop;
    const x2 = tMidX;
    const y2 = tBottom + 2;
    const midY = (y1 + y2) / 2;
    return `M ${x1} ${y1} C ${x1} ${midY}, ${x2} ${midY}, ${x2} ${y2}`;
  }

  #renderCometOnPath(pathEl: SVGPathElement, totalLength: number, progress: number): void {
    if (this.#particlesLayer === null || totalLength <= 0) {
      return;
    }

    const trailOffsets = [0.1, 0.05, 0] as const;
    const radii = [2.6, 3.8, 5.2] as const;
    const opacities = [0.28, 0.55, 1] as const;

    for (let index = 0; index < trailOffsets.length; index += 1) {
      const offset = trailOffsets[index] ?? 0;
      const sampleT = Math.max(0, Math.min(1, progress - offset));
      const point = pathEl.getPointAtLength(sampleT * totalLength);

      if (index === trailOffsets.length - 1) {
        const halo = document.createElementNS(SVG_NS, "circle");
        halo.setAttribute("cx", point.x.toFixed(1));
        halo.setAttribute("cy", point.y.toFixed(1));
        halo.setAttribute("r", "11");
        halo.setAttribute("class", "pipeline-particle-halo");
        this.#particlesLayer.appendChild(halo);
      }

      const dot = document.createElementNS(SVG_NS, "circle");
      dot.setAttribute("cx", point.x.toFixed(1));
      dot.setAttribute("cy", point.y.toFixed(1));
      dot.setAttribute("r", String(radii[index] ?? 4));
      dot.setAttribute("opacity", String(opacities[index] ?? 1));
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
      edge.pathEl.classList.remove("is-active", "is-warn", "is-error");
      edge.pathEl.setAttribute("marker-end", "url(#pipeline-arrow)");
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
