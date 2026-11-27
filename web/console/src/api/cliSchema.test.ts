import { describe, expect, it } from "vitest";
import realSchema from "@/test/fixtures/cli-schema.json";
import { CliSchemaError, parseCliSchema } from "./cliSchema";

describe("parseCliSchema", () => {
  it("parses the real GET /api/v1/cli/schema response captured from log-terminal", () => {
    const schema = parseCliSchema(realSchema);

    expect(schema.binary).toBe("facepay-admin");
    expect(schema.adminApiConfigured).toBe(false);
    expect(schema.commands).toHaveLength(realSchema.commands.length);
    expect(schema.commands.length).toBeGreaterThan(10);
    expect(schema.globalOptions.find((opt) => opt.id === "tenant")?.webBlocked).toBe(false);
    expect(schema.globalOptions.find((opt) => opt.id === "cert")?.webBlocked).toBe(true);

    const erase = schema.commands.find((cmd) => cmd.actionId === "users.erase");
    expect(erase).toMatchObject({
      path: ["users", "erase"],
      group: "users",
      executionMode: "remote_mtls",
      risk: "confirm",
      mutation: { irreversible: true, requiresReason: true, confirmKind: "short_target" },
    });
    expect(erase?.positionals[0]).toMatchObject({ name: "user_id", required: true });
    expect(erase?.webBlockedFlags).toContain("--yes");

    const logLevelSet = schema.commands.find((cmd) => cmd.actionId === "system.log-level.set");
    expect(logLevelSet?.executionMode).toBe("hybrid");
    expect(logLevelSet?.positionals[0]?.possibleValues).toEqual(["off", "important", "all"]);
  });

  it("rejects responses that are not a schema instead of rendering an empty rail", () => {
    expect(() => parseCliSchema(null)).toThrow(CliSchemaError);
    expect(() => parseCliSchema([])).toThrow(CliSchemaError);
    expect(() => parseCliSchema({ binary: "facepay-admin" })).toThrow(/commands/);
  });

  it("falls back to the most restrictive safety metadata for unknown values", () => {
    const schema = parseCliSchema({
      commands: [
        { path: ["users", "erase"], risk: "whatever", executionMode: "teleport", mutation: {} },
        { path: [] },
        "garbage",
      ],
    });

    expect(schema.commands).toHaveLength(1);
    expect(schema.commands[0]).toMatchObject({
      risk: "confirm",
      executionMode: "remote_mtls",
      webAllowed: false,
      mutation: { irreversible: true, requiresReason: true, confirmKind: "short_target" },
    });
  });
});
