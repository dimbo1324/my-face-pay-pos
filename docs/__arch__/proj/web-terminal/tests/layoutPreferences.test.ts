import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { SafeStorage } from "../src/core/SafeStorage.ts";
import { LayoutPreferences } from "../src/services/LayoutPreferences.ts";

describe("LayoutPreferences", () => {
  it("dismisses, counts by prefix, and restores tiles with persistence", () => {
    const storage = new SafeStorage(null);
    const prefs = new LayoutPreferences(storage);
    let notifications = 0;
    const unsub = prefs.subscribe(() => {
      notifications += 1;
    });

    assert.equal(prefs.isDismissed("overview:kpi-errors"), false);
    assert.equal(prefs.hiddenCountForPrefix("overview:"), 0);

    prefs.dismissTile("overview:kpi-errors");
    prefs.dismissTile("overview:panel-alerts");
    prefs.dismissTile("services:gateway");
    // Duplicate dismiss should be a no-op
    prefs.dismissTile("overview:kpi-errors");

    assert.equal(prefs.isDismissed("overview:kpi-errors"), true);
    assert.equal(prefs.isDismissed("overview:panel-alerts"), true);
    assert.equal(prefs.isDismissed("services:gateway"), true);
    assert.equal(prefs.hiddenCountForPrefix("overview:"), 2);
    assert.equal(prefs.hiddenCountForPrefix("services:"), 1);
    assert.equal(notifications, 3);

    // Reload from storage to confirm persistence
    const reloaded = new LayoutPreferences(storage);
    assert.equal(reloaded.isDismissed("overview:kpi-errors"), true);
    assert.equal(reloaded.hiddenCountForPrefix("overview:"), 2);
    assert.equal(reloaded.hiddenCountForPrefix("services:"), 1);

    prefs.restoreByPrefix("overview:");
    assert.equal(prefs.hiddenCountForPrefix("overview:"), 0);
    assert.equal(prefs.isDismissed("overview:kpi-errors"), false);
    assert.equal(prefs.isDismissed("services:gateway"), true);
    assert.equal(notifications, 4);

    unsub();
    prefs.restoreByPrefix("services:");
    assert.equal(notifications, 4);
  });

  it("toggles wide tile state and persists it", () => {
    const storage = new SafeStorage(null);
    const prefs = new LayoutPreferences(storage);

    assert.equal(prefs.isWideTile("services:nats"), false);

    prefs.toggleWideTile("services:nats");
    assert.equal(prefs.isWideTile("services:nats"), true);

    const reloaded = new LayoutPreferences(storage);
    assert.equal(reloaded.isWideTile("services:nats"), true);

    reloaded.toggleWideTile("services:nats");
    assert.equal(reloaded.isWideTile("services:nats"), false);
  });

  it("clamps split ratios to 22..78 and persists updates", () => {
    const storage = new SafeStorage(null);
    const prefs = new LayoutPreferences(storage);

    assert.equal(prefs.getSplitRatio("overview-bottom", 50), 50);
    assert.equal(prefs.getSplitRatio("traces-split", 34), 34);
    assert.equal(prefs.getSplitRatio("clamped-low-fallback", 5), 22);
    assert.equal(prefs.getSplitRatio("clamped-high-fallback", 95), 78);

    prefs.setSplitRatio("overview-bottom", 10);
    assert.equal(prefs.getSplitRatio("overview-bottom", 50), 22);

    prefs.setSplitRatio("overview-bottom", 92);
    assert.equal(prefs.getSplitRatio("overview-bottom", 50), 78);

    prefs.setSplitRatio("overview-bottom", 61.34);
    assert.equal(prefs.getSplitRatio("overview-bottom", 50), 61.3);

    const reloaded = new LayoutPreferences(storage);
    assert.equal(reloaded.getSplitRatio("overview-bottom", 50), 61.3);
  });
});
