import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  PIPELINE_EDGES,
  PIPELINE_NODES,
  getPipelineNodeSpec,
  resolvePipelineNode,
} from "../src/domain/pipelineModel.ts";
import { I18nService } from "../src/i18n/I18nService.ts";

describe("pipelineModel", () => {
  it("defines exactly 8 pipeline nodes across 2 rows of 4 columns", () => {
    assert.equal(PIPELINE_NODES.length, 8);

    const row1 = PIPELINE_NODES.filter((node) => node.row === 1);
    const row2 = PIPELINE_NODES.filter((node) => node.row === 2);

    assert.deepEqual(
      row1.map((node) => `${node.step}:${node.id}:${node.col}`),
      [
        "01:android-pos:1",
        "02:gateway:2",
        "03:nats:3",
        "04:biometric-worker:4",
      ],
    );

    assert.deepEqual(
      row2.map((node) => `${node.step}:${node.id}:${node.col}`),
      [
        "05:identity-service:1",
        "06:storage:2",
        "07:payment-adapter:3",
        "08:audit-service:4",
      ],
    );

    for (const node of PIPELINE_NODES) {
      assert.ok(I18nService.isTranslationKey(node.titleKey), `Invalid titleKey ${node.titleKey}`);
      assert.ok(
        I18nService.isTranslationKey(node.subtitleKey),
        `Invalid subtitleKey ${node.subtitleKey}`,
      );
      assert.equal(getPipelineNodeSpec(node.id)?.id, node.id);
    }
  });

  it("defines 7 directed edges connecting valid pipeline stages", () => {
    assert.equal(PIPELINE_EDGES.length, 7);

    const nodeIds = new Set(PIPELINE_NODES.map((node) => node.id));
    for (const edge of PIPELINE_EDGES) {
      assert.ok(nodeIds.has(edge.from), `Unknown edge source ${edge.from}`);
      assert.ok(nodeIds.has(edge.to), `Unknown edge target ${edge.to}`);
      assert.ok(edge.protocol.trim().length > 0);
    }

    assert.deepEqual(
      PIPELINE_EDGES.map((edge) => `${edge.from}->${edge.to}`),
      [
        "android-pos->gateway",
        "gateway->nats",
        "nats->biometric-worker",
        "biometric-worker->identity-service",
        "identity-service->storage",
        "identity-service->payment-adapter",
        "payment-adapter->audit-service",
      ],
    );
  });

  it("resolves backend nodes, services, and storage aliases accurately", () => {
    assert.equal(resolvePipelineNode("qdrant", "identity-service", "vector search"), "storage");
    assert.equal(resolvePipelineNode("postgres", "postgres", "insert ledger"), "storage");
    assert.equal(resolvePipelineNode("android-pos", "android", "bestshot"), "android-pos");
    assert.equal(resolvePipelineNode("gateway", "gateway", "published to nats"), "gateway");
    assert.equal(resolvePipelineNode("nats", "nats", "jetstream ack"), "nats");
    assert.equal(
      resolvePipelineNode("biometric-worker", "biometric-worker", "sface embedding"),
      "biometric-worker",
    );
    assert.equal(
      resolvePipelineNode("identity-service", "identity-service", "1:N matched"),
      "identity-service",
    );
    assert.equal(
      resolvePipelineNode("payment-adapter", "payment-adapter", "sale approved"),
      "payment-adapter",
    );
    assert.equal(
      resolvePipelineNode("audit-service", "audit-service", "hash chain appended"),
      "audit-service",
    );
    assert.equal(resolvePipelineNode("tooling", "xtask", "cargo clippy ok"), null);
    assert.equal(
      resolvePipelineNode("", "tooling", "qdrant collection warmed"),
      "storage",
    );
  });
});
