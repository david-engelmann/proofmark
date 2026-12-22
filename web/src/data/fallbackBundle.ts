import type { WebBundle } from "./types";

// Placeholder replaced automatically by `proofmark flagship --web-json web/src/data/bundle.json`.
export const FALLBACK_BUNDLE: WebBundle = {
  schema: "proofmark.web_bundle.v1",
  data_origin: "analytical_hopper_model_pending_databricks_validation",
  axioms_audited: ["propext", "Classical.choice", "Quot.sound"],
  certificates: [],
  roofline: [],
};
