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
    expect(bundle.roofline).toHaveLength(54);
  });

  it("keeps tree_depth invariant and scales modeled TFLOP/s monotonically across B=1, 37, 128", () => {
    const keys = new Set(bundle.roofline.map((r) => `${r.kernel_id}::${r.variant}`));
    expect(keys.size).toBe(18);
    for (const key of keys) {
      const [kernel_id, variant] = key.split("::");
      const r1 = bundle.roofline.find(
        (r) => r.kernel_id === kernel_id && r.variant === variant && r.batch_size === 1,
      );
      const r37 = bundle.roofline.find(
        (r) => r.kernel_id === kernel_id && r.variant === variant && r.batch_size === 37,
      );
      const r128 = bundle.roofline.find(
        (r) => r.kernel_id === kernel_id && r.variant === variant && r.batch_size === 128,
      );
      expect(r1).toBeDefined();
      expect(r37).toBeDefined();
      expect(r128).toBeDefined();
      expect(r1!.tree_depth).toBe(r37!.tree_depth);
      expect(r37!.tree_depth).toBe(r128!.tree_depth);
      expect(r1!.arithmetic_intensity).toBe(r37!.arithmetic_intensity);
      expect(r37!.arithmetic_intensity).toBe(r128!.arithmetic_intensity);
      expect(r128!.achieved_tflops).toBeGreaterThanOrEqual(r37!.achieved_tflops);
      expect(r37!.achieved_tflops).toBeGreaterThanOrEqual(r1!.achieved_tflops);
    }
  });

  it("records real 5-round closed-loop e-graph counterexample pruning", () => {
    expect(optTrace.rounds.length).toBe(5);
    expect(optTrace.rounds[optTrace.rounds.length - 1].lean_certified).toBe(true);
    expect(optTrace.winning_schedule.id).toBe("rmsnorm_bi_certified_vec4");
  });
});
