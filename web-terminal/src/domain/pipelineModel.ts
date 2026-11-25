import type { TranslationKey } from "../i18n/TranslationDictionary.ts";
import type { PipelineNodeId } from "./types.ts";

export interface PipelineNodeSpec {
  readonly id: PipelineNodeId;
  readonly step: string;
  readonly icon: string;
  readonly row: 1 | 2;
  readonly col: 1 | 2 | 3 | 4;
  readonly titleKey: TranslationKey;
  readonly subtitleKey: TranslationKey;
  readonly filterService: string;
}

export interface PipelineEdgeSpec {
  readonly id: string;
  readonly from: PipelineNodeId;
  readonly to: PipelineNodeId;
  readonly protocol: string;
}

export const PIPELINE_NODES: readonly PipelineNodeSpec[] = [
  {
    id: "android-pos",
    step: "01",
    icon: "smartphone",
    row: 1,
    col: 1,
    titleKey: "node.androidPos.title",
    subtitleKey: "node.androidPos.subtitle",
    filterService: "android-pos",
  },
  {
    id: "gateway",
    step: "02",
    icon: "shield",
    row: 1,
    col: 2,
    titleKey: "node.gateway.title",
    subtitleKey: "node.gateway.subtitle",
    filterService: "gateway",
  },
  {
    id: "nats",
    step: "03",
    icon: "share",
    row: 1,
    col: 3,
    titleKey: "node.nats.title",
    subtitleKey: "node.nats.subtitle",
    filterService: "nats",
  },
  {
    id: "biometric-worker",
    step: "04",
    icon: "scan",
    row: 1,
    col: 4,
    titleKey: "node.biometricWorker.title",
    subtitleKey: "node.biometricWorker.subtitle",
    filterService: "biometric-worker",
  },
  {
    id: "identity-service",
    step: "05",
    icon: "users",
    row: 2,
    col: 1,
    titleKey: "node.identityService.title",
    subtitleKey: "node.identityService.subtitle",
    filterService: "identity-service",
  },
  {
    id: "storage",
    step: "06",
    icon: "database",
    row: 2,
    col: 2,
    titleKey: "node.storage.title",
    subtitleKey: "node.storage.subtitle",
    filterService: "storage",
  },
  {
    id: "payment-adapter",
    step: "07",
    icon: "credit-card",
    row: 2,
    col: 3,
    titleKey: "node.paymentAdapter.title",
    subtitleKey: "node.paymentAdapter.subtitle",
    filterService: "payment-adapter",
  },
  {
    id: "audit-service",
    step: "08",
    icon: "lock",
    row: 2,
    col: 4,
    titleKey: "node.auditService.title",
    subtitleKey: "node.auditService.subtitle",
    filterService: "audit-service",
  },
] as const;

export const PIPELINE_EDGES: readonly PipelineEdgeSpec[] = [
  {
    id: "android-pos->gateway",
    from: "android-pos",
    to: "gateway",
    protocol: "HTTPS mTLS",
  },
  {
    id: "gateway->nats",
    from: "gateway",
    to: "nats",
    protocol: "NATS Protobuf",
  },
  {
    id: "nats->biometric-worker",
    from: "nats",
    to: "biometric-worker",
    protocol: "NATS RPC",
  },
  {
    id: "biometric-worker->identity-service",
    from: "biometric-worker",
    to: "identity-service",
    protocol: "NATS Protobuf",
  },
  {
    id: "identity-service->storage",
    from: "identity-service",
    to: "storage",
    protocol: "Qdrant / SQL",
  },
  {
    id: "identity-service->payment-adapter",
    from: "identity-service",
    to: "payment-adapter",
    protocol: "NATS JetStream",
  },
  {
    id: "payment-adapter->audit-service",
    from: "payment-adapter",
    to: "audit-service",
    protocol: "JetStream Event",
  },
] as const;

const DIRECT_NODE_MAP: Readonly<Record<string, PipelineNodeId>> = {
  "android-pos": "android-pos",
  android_pos: "android-pos",
  android: "android-pos",
  gateway: "gateway",
  nats: "nats",
  "biometric-worker": "biometric-worker",
  biometric_worker: "biometric-worker",
  "identity-service": "identity-service",
  identity_service: "identity-service",
  qdrant: "storage",
  postgres: "storage",
  postgresql: "storage",
  storage: "storage",
  "payment-adapter": "payment-adapter",
  payment_adapter: "payment-adapter",
  "audit-service": "audit-service",
  audit_service: "audit-service",
};

function matchKeyword(text: string): PipelineNodeId | null {
  const normalized = text.trim().toLowerCase();
  if (normalized.length === 0 || normalized === "tooling") {
    return null;
  }

  const direct = DIRECT_NODE_MAP[normalized];
  if (direct !== undefined) {
    return direct;
  }

  if (
    normalized.includes("qdrant") ||
    normalized.includes("postgres") ||
    normalized.includes("sqlx") ||
    normalized.includes("storage")
  ) {
    return "storage";
  }

  if (normalized.includes("android") || normalized.includes("bestshot")) {
    return "android-pos";
  }

  if (
    normalized.includes("biometric") ||
    normalized.includes("minifasnet") ||
    normalized.includes("sface")
  ) {
    return "biometric-worker";
  }

  if (normalized.includes("identity")) {
    return "identity-service";
  }

  if (normalized.includes("payment") || normalized.includes("bank")) {
    return "payment-adapter";
  }

  if (normalized.includes("audit")) {
    return "audit-service";
  }

  if (normalized.includes("gateway")) {
    return "gateway";
  }

  if (normalized.includes("nats") || normalized.includes("jetstream")) {
    return "nats";
  }

  return null;
}

export function resolvePipelineNode(
  node: string,
  service: string,
  message: string,
): PipelineNodeId | null {
  const fromNode = matchKeyword(node);
  if (fromNode !== null) {
    return fromNode;
  }

  const fromService = matchKeyword(service);
  if (fromService !== null) {
    return fromService;
  }

  return matchKeyword(message);
}

export function getPipelineNodeSpec(id: PipelineNodeId): PipelineNodeSpec | null {
  return PIPELINE_NODES.find((spec) => spec.id === id) ?? null;
}
