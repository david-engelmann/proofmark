import { useMemo, useState } from "react";
import rawBundle from "./data/bundle.json";
import rawOptimize from "./data/optimize_rmsnorm.json";
import {
  CANARY_SUITE,
  type OptimizationTrace,
  type ProofCertificate,
  type RooflineRow,
  type WebBundle,
} from "./data/types";

const bundle = rawBundle as WebBundle;
const optTrace = rawOptimize as OptimizationTrace;

type TabId = "roofline" | "egraph" | "certs" | "canary";

const VARIANT_META: Record<string, { label: string; color: string; hollow?: boolean }> = {
  unconstrained_atomic: {
    label: "Unconstrained Atomic (non-invariant)",
    color: "#f87171",
    hollow: true,
  },
  naive_fixed_tree: { label: "Naive Fixed-Tree (baseline)", color: "#fbbf24" },
  proofmark_certified: { label: "proofmark Certified (Lean 4 + egglog)", color: "#34d399" },
};

const FLAGSHIP_FIXTURE_FILES: Record<string, string> = {
  rmsnorm_bi: "01_rmsnorm_bi.ptx",
  gemm_fixed_tree: "02_gemm_fixed_tree.ptx",
  online_softmax_splitkv: "03_online_softmax_splitkv.ptx",
  selective_ssm_associative_scan: "04_selective_ssm_associative_scan.ptx",
  rolling_lob_ofi_imbalance: "05_rolling_lob_ofi_imbalance.ptx",
  fused_rotary_ce_lse: "06_fused_rotary_ce_lse.ptx",
};

export function App() {
  const [tab, setTab] = useState<TabId>("roofline");
  const [batchFilter, setBatchFilter] = useState<number>(37);
  const [selectedKernel, setSelectedKernel] = useState<string>(
    bundle.certificates[0]?.payload.kernel_id ?? "rmsnorm_bi",
  );
  const [copiedKernel, setCopiedKernel] = useState<string | null>(null);

  const handleDownloadCert = (cert: ProofCertificate) => {
    const json = JSON.stringify(cert, null, 2);
    const blob = new Blob([json], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${cert.payload.kernel_id}.proofmark.json`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  };

  const handleCopyVerifyCmd = async (cert: ProofCertificate) => {
    const kid = cert.payload.kernel_id;
    const ptxFile = FLAGSHIP_FIXTURE_FILES[kid] ?? `${kid}.ptx`;
    const cmd = `proofmark verify fixtures/flagship/${ptxFile} --cert artifacts/certs/${kid}.proofmark.json --paranoid`;
    try {
      await navigator.clipboard.writeText(cmd);
    } catch {
      // Clipboard API may be unavailable in restricted contexts.
    }
    setCopiedKernel(kid);
    window.setTimeout(() => {
      setCopiedKernel((prev) => (prev === kid ? null : prev));
    }, 2000);
  };

  const rooflineRows = useMemo(
    () => bundle.roofline.filter((r) => r.batch_size === batchFilter),
    [batchFilter],
  );

  const selectedCert: ProofCertificate | undefined = useMemo(
    () => bundle.certificates.find((c) => c.payload.kernel_id === selectedKernel),
    [selectedKernel],
  );

  return (
    <div className="shell">
      <header className="header">
        <div>
          <div className="brand-row">
            <div className="logo-mark">pm</div>
            <h1>proofmark</h1>
          </div>
          <p className="subtitle">
            Superoptimize GPU kernels without silently breaking IEEE-754 determinism, memory
            bounds, or thread safety — non-associative <code>egglog 3.0.0</code> e-graphs,
            zero-Mathlib Lean <code>v4.36.0</code> proofs, and fail-closed Ed25519 PTX certificates.
          </p>
        </div>
        <div className="badge-row">
          <span className="badge ok">Lean v4.36.0 · 0 sorry</span>
          <span className="badge ok">CanarySuite 12/12 Convicted</span>
          <span className="badge warn">H100 Pending Databricks</span>
        </div>
      </header>

      <div className="banner">
        <strong>Hardware &amp; Data Honesty Notice:</strong> All cryptographic certificates, Lean
        4.36.0 verdicts, and 12/12 canary convictions shown below are generated and verified locally.
        Hopper H100 (<code>sm_90a</code>) roofline TFLOP/s and HBM3 GB/s curves are{" "}
        <strong>analytical estimates pending Databricks H100 validation</strong> — not measured GPU
        benchmarks.
      </div>

      <section className="stats-grid">
        <div className="stat-card">
          <div className="stat-label">Certified Flagships</div>
          <div className="stat-value" style={{ color: "var(--green)" }}>
            {bundle.certificates.length} / 6
          </div>
          <div className="stat-note">Signed RFC 8785 + Ed25519</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">CanarySuite</div>
          <div className="stat-value" style={{ color: "var(--red)" }}>
            {CANARY_SUITE.length} / 12
          </div>
          <div className="stat-note">Defective PTX kernels convicted</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">Axiom Audit</div>
          <div className="stat-value" style={{ color: "var(--accent)" }}>
            {bundle.axioms_audited.length} std
          </div>
          <div className="stat-note">{bundle.axioms_audited.join(", ")}</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">Precondition Witness</div>
          <div className="stat-value" style={{ color: "var(--purple)" }}>
            37×129×257×513
          </div>
          <div className="stat-note">Non-divisible tail witness</div>
        </div>
      </section>

      <nav className="tabs" role="tablist">
        <button
          className={`tab-btn ${tab === "roofline" ? "active" : ""}`}
          onClick={() => setTab("roofline")}
        >
          Roofline &amp; Pareto Explorer
        </button>
        <button
          className={`tab-btn ${tab === "egraph" ? "active" : ""}`}
          onClick={() => setTab("egraph")}
        >
          E-Graph Pruning Loop ({optTrace.rounds.length} rounds)
        </button>
        <button
          className={`tab-btn ${tab === "certs" ? "active" : ""}`}
          onClick={() => setTab("certs")}
        >
          Proof Certificates (PO-01..PO-06)
        </button>
        <button
          className={`tab-btn ${tab === "canary" ? "active" : ""}`}
          onClick={() => setTab("canary")}
        >
          CanarySuite (12 Convictions)
        </button>
      </nav>

      {tab === "egraph" && (
        <section className="panel">
          <h2>Closed-Loop Proof-Gated Synthesis: {optTrace.kernel_id}</h2>
          <p className="panel-sub">
            Live trace emitted by <code>proofmark optimize rmsnorm_bi --json</code>: non-associative{" "}
            <code>egglog 3.0.0</code> selects lowest-cost unbanned schedule; Lean{" "}
            <code>v4.36.0</code> verifies <code>PO-01</code>..<code>PO-06</code> and injects
            counterexample bans until certified.
          </p>
          <div style={{ overflowX: "auto" }}>
            <table>
              <thead>
                <tr>
                  <th>Round</th>
                  <th>Candidate Schedule</th>
                  <th>Cost</th>
                  <th>E-Graph Tuples</th>
                  <th>Lean Verdict</th>
                  <th>Failed / Banned</th>
                </tr>
              </thead>
              <tbody>
                {optTrace.rounds.map((r) => (
                  <tr key={r.round}>
                    <td>{r.round}</td>
                    <td>{r.selected_schedule}</td>
                    <td>{r.selected_cost}</td>
                    <td>{r.egraph_tuples}</td>
                    <td>
                      <span className={`badge ${r.lean_certified ? "ok" : "fail"}`}>
                        {r.lean_certified ? "CERTIFIED" : "PRUNED"}
                      </span>
                    </td>
                    <td>
                      {r.failed_obligations.length > 0
                        ? r.failed_obligations.join(", ")
                        : `Winner (${optTrace.error_bound_formula})`}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="panel-sub" style={{ marginTop: 12 }}>
            Winning schedule: <code>{optTrace.winning_schedule.id}</code> (tile=
            {optTrace.winning_schedule.tile_size}, vec={optTrace.winning_schedule.vec_width},
            tree_sig=<code>{optTrace.winning_schedule.tree_sig}</code>, depth=
            {optTrace.winning_schedule.tree_depth}, error bound=
            <code>{optTrace.error_bound_formula}</code>).
          </p>
        </section>
      )}

      {tab === "roofline" && (
        <section className="panel">
          <h2>Analytical Hopper Cost-of-Determinism Frontier (sm_90a)</h2>
          <p className="panel-sub">
            Schema: <code>proofmark.roofline_cert.v1</code> · Pending Databricks H100 validation.
            Log-log arithmetic intensity vs modeled FP32/TF32 throughput across unconstrained atomic,
            naive fixed-tree, and proofmark-certified schedules.
          </p>

          <div className="controls">
            <span style={{ fontSize: 12, color: "var(--muted)", fontFamily: "var(--mono)" }}>
              Batch size B =
            </span>
            {[1, 37, 128].map((b) => (
              <button
                key={b}
                className={`chip ${batchFilter === b ? "selected" : ""}`}
                onClick={() => setBatchFilter(b)}
              >
                B={b}
                {b === 37 ? " (witness)" : ""}
              </button>
            ))}
            <span className="badge ok" style={{ marginLeft: "auto" }}>
              PO-04: tree_depth invariant across B=1, 37, 128
            </span>
          </div>

          <RooflineChart rows={rooflineRows} />

          <div className="legend">
            {Object.entries(VARIANT_META).map(([key, meta]) => (
              <span key={key}>
                <span
                  className="dot"
                  style={
                    meta.hollow
                      ? { background: "transparent", border: `2px solid ${meta.color}` }
                      : { background: meta.color }
                  }
                />
                {meta.label}
              </span>
            ))}
          </div>

          <div style={{ marginTop: 20, overflowX: "auto" }}>
            <table>
              <thead>
                <tr>
                  <th>Kernel</th>
                  <th>Variant</th>
                  <th>AI (FLOP/B)</th>
                  <th>Model TFLOP/s*</th>
                  <th>Model HBM GB/s*</th>
                  <th>Tree Depth</th>
                  <th>Certified</th>
                </tr>
              </thead>
              <tbody>
                {rooflineRows.map((row) => (
                  <tr key={`${row.kernel_id}-${row.variant}-${row.batch_size}`}>
                    <td>{row.kernel_id}</td>
                    <td>{row.variant}</td>
                    <td>{row.arithmetic_intensity.toFixed(2)}</td>
                    <td>{row.achieved_tflops.toFixed(2)}</td>
                    <td>{row.hbm_gbps.toFixed(1)}</td>
                    <td>{row.tree_depth}</td>
                    <td>
                      <span className={`badge ${row.certified ? "ok" : "fail"}`}>
                        {row.certified ? "PASS" : "UNSAFE"}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="panel-sub" style={{ marginTop: 10 }}>
            * Analytical Hopper roofline model figures exported to{" "}
            <code>artifacts/roofline_analytical.arrow</code>; pending Databricks H100 measurement.
          </p>
        </section>
      )}

      {tab === "certs" && (
        <section className="panel">
          <h2>Signed RFC 8785 + SHA-256 + Ed25519 Proof Certificates</h2>
          <p className="panel-sub">
            Every certificate binds source hash, PTX SHA-256, target SM, Lean theorem digest,
            non-divisible PreconditionWitness hash, and exact <code>(1 + u)^depth</code> error bound.
          </p>
          <div className="split">
            <div className="kernel-list">
              {bundle.certificates.map((cert) => (
                <button
                  key={cert.payload.kernel_id}
                  className={`kernel-item ${
                    selectedKernel === cert.payload.kernel_id ? "selected" : ""
                  }`}
                  onClick={() => setSelectedKernel(cert.payload.kernel_id)}
                >
                  <div className="kernel-name">{cert.payload.kernel_id}</div>
                  <div className="kernel-meta">
                    {cert.payload.tree_signature} · depth {cert.payload.tree_depth} ·{" "}
                    {cert.payload.error_bound_formula}
                  </div>
                </button>
              ))}
            </div>

            {selectedCert && (
              <div className="cert-box">
                <div className="kv-grid">
                  <span className="kv-key">schema</span>
                  <span className="kv-val">{selectedCert.payload.schema}</span>
                  <span className="kv-key">sm_target</span>
                  <span className="kv-val">{selectedCert.payload.sm_target}</span>
                  <span className="kv-key">tree_signature</span>
                  <span className="kv-val">{selectedCert.payload.tree_signature}</span>
                  <span className="kv-key">error_bound</span>
                  <span className="kv-val" style={{ color: "var(--green)" }}>
                    {selectedCert.payload.error_bound_formula} ({selectedCert.payload.fp_format})
                  </span>
                  <span className="kv-key">witness_dims</span>
                  <span className="kv-val">
                    B={selectedCert.payload.precondition_witness.b}, M=
                    {selectedCert.payload.precondition_witness.m}, N=
                    {selectedCert.payload.precondition_witness.n}, K=
                    {selectedCert.payload.precondition_witness.k}, TP=
                    {selectedCert.payload.precondition_witness.tp_degree}
                  </span>
                  <span className="kv-key">ptx_sha256</span>
                  <span className="kv-val">{selectedCert.payload.ptx_sha256}</span>
                  <span className="kv-key">jcs_sha256</span>
                  <span className="kv-val">{selectedCert.payload_jcs_sha256}</span>
                  <span className="kv-key">ed25519_sig</span>
                  <span className="kv-val">{selectedCert.signature_hex.slice(0, 48)}...</span>
                  <span className="kv-key">axioms_used</span>
                  <span className="kv-val">{selectedCert.payload.axioms_used.join(", ")}</span>
                </div>
                <div className="ob-row">
                  {selectedCert.payload.obligations_passed.map((ob) => (
                    <span key={ob} className="badge ok">
                      {ob} PASS
                    </span>
                  ))}
                </div>
                <div className="cert-actions">
                  <button className="btn-sm" onClick={() => handleDownloadCert(selectedCert)}>
                    Download .proofmark.json
                  </button>
                  <button
                    className="btn-sm"
                    onClick={() => void handleCopyVerifyCmd(selectedCert)}
                  >
                    {copiedKernel === selectedCert.payload.kernel_id
                      ? "Copied!"
                      : "Copy proofmark verify --paranoid"}
                  </button>
                </div>
              </div>
            )}
          </div>
        </section>
      )}

      {tab === "canary" && (
        <section className="panel">
          <h2>CanarySuite: 12/12 Defective PTX Kernels Convicted</h2>
          <p className="panel-sub">
            Every seeded defect across <code>PO-01</code>..<code>PO-04</code> fails closed with exit
            code <code>2</code> and a counterexample witness via Lean <code>v4.36.0</code>.
          </p>
          <div style={{ overflowX: "auto" }}>
            <table>
              <thead>
                <tr>
                  <th>PTX Fixture</th>
                  <th>Obligation</th>
                  <th>Defect Mechanism</th>
                  <th>Verdict</th>
                </tr>
              </thead>
              <tbody>
                {CANARY_SUITE.map((c) => (
                  <tr key={c.file}>
                    <td>{c.file}</td>
                    <td>
                      <span className="badge warn">{c.obligation}</span>
                    </td>
                    <td style={{ fontFamily: "var(--sans)" }}>{c.defect}</td>
                    <td>
                      <span className="badge fail">{c.status}</span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}

      <footer className="footer">
        <span>Apache-2.0 · proofmark v0.1.0 · Non-associative IEEE-754 e-graph superoptimizer</span>
        <span>
          <a href="https://github.com/david-engelmann/proofmark">GitHub</a> · Lean v4.36.0 · egglog
          3.0.0 · Arrow 60.2
        </span>
      </footer>
    </div>
  );
}

function RooflineChart({ rows }: { rows: RooflineRow[] }) {
  const width = 840;
  const height = 320;
  const padL = 62;
  const padR = 40;
  const padT = 26;
  const padB = 48;

  const minLogX = Math.log10(1);
  const maxLogX = Math.log10(400);
  const minLogY = Math.log10(1);
  const maxLogY = Math.log10(1200);

  const sx = (ai: number) =>
    padL + ((Math.log10(Math.max(ai, 1)) - minLogX) / (maxLogX - minLogX)) * (width - padL - padR);
  const sy = (tf: number) =>
    height -
    padB -
    ((Math.log10(Math.max(tf, 1)) - minLogY) / (maxLogY - minLogY)) * (height - padT - padB);

  // H100 SXM5 analytical roofline ridge: min(989 TFLOP/s BF16, 3.35 TB/s * AI)
  const ridgePts = [1, 2, 4, 8, 16, 32, 64, 128, 256, 295.2, 400]
    .map((ai) => `${sx(ai).toFixed(1)},${sy(Math.min(989, (3350 * ai) / 1000)).toFixed(1)}`)
    .join(" ");

  return (
    <div className="svg-wrap">
      <svg viewBox={`0 0 ${width} ${height}`} width="100%" style={{ maxWidth: width }}>
        {[1, 10, 100, 400].map((x) => (
          <g key={`x-${x}`}>
            <line
              x1={sx(x)}
              x2={sx(x)}
              y1={padT}
              y2={height - padB}
              stroke="#1f2d42"
              strokeDasharray="4 4"
            />
            <text
              x={sx(x)}
              y={height - padB + 18}
              fill="#8b9bb4"
              fontSize="11"
              textAnchor="middle"
              fontFamily="var(--mono)"
            >
              {x}
            </text>
          </g>
        ))}
        {[1, 10, 100, 1000].map((y) => (
          <g key={`y-${y}`}>
            <line
              x1={padL}
              x2={width - padR}
              y1={sy(y)}
              y2={sy(y)}
              stroke="#1f2d42"
              strokeDasharray="4 4"
            />
            <text
              x={padL - 10}
              y={sy(y) + 4}
              fill="#8b9bb4"
              fontSize="11"
              textAnchor="end"
              fontFamily="var(--mono)"
            >
              {y}
            </text>
          </g>
        ))}

        <polyline fill="none" stroke="#38bdf8" strokeWidth="2" opacity="0.7" points={ridgePts} />
        <text
          x={sx(42)}
          y={sy(340)}
          fill="#38bdf8"
          fontSize="11"
          textAnchor="end"
          fontFamily="var(--mono)"
        >
          H100 SXM5 roof (3.35 TB/s, 989 TF BF16 spec)
        </text>

        {rows.map((r) => {
          const meta = VARIANT_META[r.variant] ?? { color: "#e6edf7", label: r.variant };
          if (r.variant === "unconstrained_atomic") {
            return (
              <circle
                key={`${r.kernel_id}-${r.variant}`}
                cx={sx(r.arithmetic_intensity)}
                cy={sy(r.achieved_tflops)}
                r={7}
                fill="none"
                stroke={meta.color}
                strokeWidth="2"
              >
                <title>{`${r.kernel_id} [${r.variant}]: ${r.achieved_tflops.toFixed(1)} TFLOP/s @ AI=${r.arithmetic_intensity.toFixed(1)} (model)`}</title>
              </circle>
            );
          }
          return (
            <circle
              key={`${r.kernel_id}-${r.variant}`}
              cx={sx(r.arithmetic_intensity)}
              cy={sy(r.achieved_tflops)}
              r={r.variant === "proofmark_certified" ? 5 : 4}
              fill={meta.color}
              stroke="#080b10"
              strokeWidth="1.2"
            >
              <title>{`${r.kernel_id} [${r.variant}]: ${r.achieved_tflops.toFixed(1)} TFLOP/s @ AI=${r.arithmetic_intensity.toFixed(1)} (model)`}</title>
            </circle>
          );
        })}

        <text
          x={(padL + width - padR) / 2}
          y={height - 10}
          fill="#8b9bb4"
          fontSize="12"
          textAnchor="middle"
          fontFamily="var(--mono)"
        >
          Arithmetic Intensity (FLOP / byte)
        </text>
        <text
          x={16}
          y={(padT + height - padB) / 2}
          fill="#8b9bb4"
          fontSize="12"
          textAnchor="middle"
          transform={`rotate(-90 16 ${(padT + height - padB) / 2})`}
          fontFamily="var(--mono)"
        >
          Modeled TFLOP/s (pending GPU)
        </text>
      </svg>
    </div>
  );
}
