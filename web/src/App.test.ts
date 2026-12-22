import { describe, expect, it } from "vitest";
import bundle from "./data/bundle.json";
import optTrace from "./data/optimize_rmsnorm.json";
import { CANARY_SUITE } from "./data/types";

describe("proofmark web bundle invariants", () => {
  it("contains all 12 CanarySuite convictions", () => {
    expect(CANARY_SUITE).toHaveLength(12);
    expect(CANARY_SUITE.every((c) => c.status === "CONVICTED")).toBe(true);
  });

  it("ships honest pending-GPU roofline metadata and 6 certificates", () => {
    expect(bundle.data_origin).toContain("pending_databricks_validation");
    expect(bundle.certificates).toHaveLength(6);
    expect(bundle.roofline.length).toBeGreaterThanOrEqual(18);
  });

  it("records real 5-round closed-loop e-graph counterexample pruning", () => {
    expect(optTrace.rounds.length).toBe(5);
    expect(optTrace.rounds[optTrace.rounds.length - 1].lean_certified).toBe(true);
    expect(optTrace.winning_schedule.id).toBe("rmsnorm_bi_certified_vec4");
  });
});
