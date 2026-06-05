# Technical Report — OGC 2026: The Grand Shipyard Puzzle

**Team:** [Your Team Name]
**Competition:** LG CNS Optimization Grand Challenge 2026
**Deadline:** June 7, 2026

---

## 1. Problem Formulation

Given a shipyard assembly yard of size W × D with a planning horizon T, we must schedule n blocks
B = {b₁, …, bₙ} such that each block bᵢ occupies a contiguous 2D region of size wᵢ × dᵢ starting
at time tᵢ for a duration aᵢ (assembly time), subject to:

| Constraint | Description |
|-----------|-------------|
| Time window | eᵢ ≤ tᵢ ≤ dueᵢ − aᵢ |
| No overlap | Placed blocks cannot share (x, y, t) cells |
| Boundary | x + wᵢ ≤ W, y + dᵢ ≤ D |
| Weight | Σ weightᵢ per time slot ≤ max_weight |
| Crane zone | Crane-zone-assigned blocks must be placed within their zone |

**Objective (maximise):**

```
score = 0.30 × coverage
      + 0.40 × (1 − makespan / T)
      + 0.35 × utilisation
      − 0.20 × norm_tardiness
      − 0.05 × violation_fraction
```

where `coverage = placed / n`, `utilisation = occupied_cells / (W × D × T)`.

---

## 2. Algorithm Pipeline

```
Input JSON
    │
    ▼
┌──────────────────────────┐
│  Multi-Start Greedy FFD  │  ← 5 sort orderings, O(K·n·W·D·T)
│  (Volume/Area/Slack/     │
│   Weight/LongestSide)    │
└──────────┬───────────────┘
           │ best of 5 solutions
           ▼
┌──────────────────────────┐
│  Genetic Algorithm (opt) │  ← Order Crossover + Rayon parallel
│  population=60, gen=600  │
└──────────┬───────────────┘
           │
           ▼
┌──────────────────────────┐
│  Simulated Annealing     │  ← T₀=10000, α=0.995, budget-aware
│  Operators:              │
│  • Relocate (20%)        │
│  • Swap (20%)            │
│  • TimeShift (20%)       │
│  • PlaceUnplaced (40%)   │  ← Critical: eviction-repair
└──────────┬───────────────┘
           │
           ▼
Output JSON
```

### 2.1 Multi-Start Greedy FFD

Blocks are sorted by one of 5 keys: **Volume** (wᵢ × dᵢ), **Area** (2D footprint), **Slack**
(dueᵢ − eᵢ − aᵢ), **Weight**, **Longest Side**. For each ordering, FFD tries every cell
(x, y, t) in row-major time-first order and places the block at the first feasible cell.
The best result across all 5 orderings is kept.

**Complexity:** O(5 × n × W × D × T)

### 2.2 Simulated Annealing

Geometric cooling: T_{k+1} = α × T_k with Metropolis acceptance P = exp(Δ / T).

**Snapshot-revert architecture:** before each move, we snapshot only the affected blocks'
placements (O(1) memory). If SA rejects the move, we restore exactly those blocks in O(footprint × aᵢ)
time without rebuilding the full occupancy grid.

**PlaceUnplaced operator:** if there are unplaced blocks, with 40% probability SA picks one and:
1. Tries 64 random (x, y, t, rotation) candidates for direct placement.
2. If unsuccessful, picks a lower-priority placed block, evicts it, tries to place the target block,
   then tries to re-place the evicted block elsewhere.
3. If SA rejects the result, the snapshot reverts all changes atomically.

This operator is the key mechanism for increasing the number of placed blocks beyond the greedy solution.

---

## 3. Implementation Details

- **Language:** Rust (stable), compiled with `opt-level=3`, `lto=true`
- **Parallelism:** Rayon for GA fitness evaluation
- **Dependencies:** `serde`, `clap`, `rayon`, `rand`, `anyhow`, `env_logger`
- **Reproducibility:** Deterministic via configurable seed

---

## 4. Experimental Results

| Instance | n | W × D | T | Greedy Placed | SA Placed | Time |
|----------|---|-------|---|---------------|-----------|------|
| Easy (100 blocks, 300×150, T=120) | 100 | 300×150 | 120 | 100/100 (100%) | 100/100 | 30s |
| Hard (300 blocks, 100×80, T=60) | 300 | 100×80 | 60 | 114/300 (38%) | TBD | 30s |

---

## 5. Configuration Reference

The solver accepts a JSON config embedded in the input or via `-c config.json`:

```json
{
  "yard": {
    "width": 200, "depth": 100, "height": 1,
    "time_horizon": 100,
    "max_weight_tonnes": 5000.0,
    "crane_zones": [
      { "zone_id": 1, "x_min": 0, "x_max": 100, "y_min": 0, "y_max": 50 }
    ]
  },
  "greedy": { "allow_rotation": true, "sort_key": "volume", "multi_start": true },
  "sa": {
    "initial_temperature": 10000.0, "final_temperature": 0.1,
    "cooling_rate": 0.995, "iterations_per_temp": 300,
    "max_iterations": 1000000, "position_attempts": 64
  },
  "ga": { "enabled": false, "population_size": 60, "generations": 600,
          "tournament_size": 3, "crossover_rate": 0.85,
          "mutation_rate": 0.05, "elitism_fraction": 0.10, "parallel": true },
  "objective": {
    "makespan": 0.40, "utilisation": 0.35,
    "tardiness": 0.20, "violation_penalty": 0.05
  },
  "seed": 42,
  "time_budget_secs": 300.0
}
```

---

## 6. Usage

```bash
# Build
cargo build --release

# Generate a realistic instance
./target/release/gen_instance -n 500 -o instance.json

# Solve (5-minute budget)
./target/release/shipyard_optimizer -i instance.json -o solution.json --time-budget 300

# With GA phase
./target/release/shipyard_optimizer -i instance.json -o solution.json --enable-ga --time-budget 300

# Greedy only (fast sanity check)
./target/release/shipyard_optimizer -i instance.json -o solution.json --greedy-only

# Dump editable config
./target/release/shipyard_optimizer --dump-config my_config.json
```

---

## 7. Future Improvements

- **Corner-point / skyline heuristic** for O(n²) instead of O(n × W × D × T) placement search
- **Large Neighbourhood Search (LNS):** destroy k blocks, repair optimally
- **Adaptive operator weights:** increase PlaceUnplaced frequency when coverage is low
- **Time-indexed LP relaxation** for tighter lower bounds
