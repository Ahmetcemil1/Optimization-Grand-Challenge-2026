# Shipyard Optimizer — OGC 2026

**"The Grand Shipyard Puzzle: Pack the Block, Beat the Clock"**

A production-grade, high-performance combinatorial optimization solver developed in Rust for the LG CNS Optimization Grand Challenge 2026. This solver integrates multiple metaheuristics to pack and schedule industrial shipyard blocks under spatial, temporal, weight, and equipment constraints.

---

## Table of Contents
1. [Overview](#overview)
2. [Algorithm Architecture](#algorithm-architecture)
3. [Prerequisites & Installation](#prerequisites--installation)
4. [Usage Guide](#usage-guide)
5. [Configuration Schema](#configuration-schema)
6. [Input & Output JSON Formats](#input--output-json-formats)
7. [Supported Constraints](#supported-constraints)

---

## Overview

In modern shipbuilding, massive hull blocks must be assembled in limited shipyard spaces and transferred within tight timelines. This solver models the problem as a **3D Packing Problem (2D Space + 1D Time)** under strict physical constraints:
* **Spatial Layout:** Placing blocks in a 2D grid ($W \times D$) without spatial overlap.
* **Temporal Scheduling:** Assigning start times ($t$) for block assembly within earliest start and due date boundaries.
* **Resources:** Checking crane compatibility zones and monitoring aggregate yard floor weight per time slot.

---

## Algorithm Architecture

The solver uses a pipeline of 4 phases to construct, optimize, and refine solutions within a strict time budget:

1. **Phase 1: Multi-Start Greedy FFD (First-Fit Decreasing)**
   * Sequentially runs 5 different heuristic sorting criteria: **Volume** ($W \times D \times H$), **Footprint Area**, **Slack** (Due Date - Earliest Start - Assembly Time), **Weight**, and **Longest Side**.
   * Places blocks at the first available $(x, y, t)$ coordinate that satisfies all constraints.
   * Keeps the highest-scoring solution as the baseline for refinement.

2. **Phase 2: Parallel Genetic Algorithm (GA) [Optional]**
   * Optimizes the sequence/order of block placement using a population of orderings decoded greedily.
   * Implements Order Crossover (OX), swap mutation, and tournament selection.
   * Utilizes multi-threaded parallel fitness evaluations via `rayon`.

3. **Phase 3: Simulated Annealing (SA)**
   * Performs local search updates using four neighborhood operators:
     * **Relocate:** Moves a block to a new position.
     * **Swap:** Exchanges placements of two blocks.
     * **TimeShift:** Shifts a block's start time.
     * **PlaceUnplaced:** Attempts to place unplaced blocks by evicting lower-priority blocks and re-arranging.
   * **Systematic Fallback:** Unlike standard SA which relies entirely on random coordinate guesses, our solver automatically falls back to a systematic grid scan (First-Fit) if random attempts fail. This guarantees finding a valid slot if one exists.

4. **Phase 4: Large Neighbourhood Search (LNS)**
   * Destroys a subset of $k$ placed blocks (adaptive size) and attempts to rebuild/repair the placement using FFD.
   * Temperature-based acceptance criteria allow worsening moves to escape local minima.
   * Highly effective at packing tightly populated yards.

---

## Prerequisites & Installation

### 1. Install Rust
Ensure you have the Rust compiler and toolchain installed:
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
```

### 2. Build the Project
Clone the repository and build in release mode:
```bash
cargo build --release
```
The optimized binaries will be available under `target/release/`.

---

## Usage Guide

### 1. Run the Optimizer
Run the solver on a problem instance with a specified time budget (e.g., 30 seconds):
```bash
./target/release/shipyard_optimizer -i test_instance.json -o solution.json --time-budget 30
```

### 2. Run with Genetic Algorithm Phase
To activate the GA phase between the Greedy and SA phases:
```bash
./target/release/shipyard_optimizer -i test_instance.json -o solution.json --enable-ga --time-budget 120
```

### 3. Fast Baseline Run
To run only the Greedy phase (instantly outputs the baseline solution):
```bash
./target/release/shipyard_optimizer -i test_instance.json -o solution.json --greedy-only
```

### 4. Custom Configuration
You can dump the default configuration file, modify parameters, and feed it to the solver:
```bash
# Dump default config
./target/release/shipyard_optimizer --dump-config config.json

# Run with custom config
./target/release/shipyard_optimizer -i test_instance.json -o solution.json -c config.json
```

### 5. Generate Test Instances
To generate a random, realistic shipyard optimization problem instance:
```bash
./target/release/gen_instance -n 100 -o custom_instance.json
```

---

## Configuration Schema

Below are the key parameters available in `config.json`:

| Category | Parameter | Default | Description |
|---|---|---|---|
| **Yard** | `yard.width` | 200 | X-dimension of the assembly yard |
| | `yard.depth` | 100 | Y-dimension of the assembly yard |
| | `yard.time_horizon` | 100 | Maximum time slots available |
| | `yard.max_weight_tonnes` | `f64::MAX` | Maximum aggregate block weight allowed at any time slot |
| **Greedy** | `greedy.allow_rotation` | `true` | Allows rotating blocks by 90 degrees |
| | `greedy.multi_start` | `true` | Runs all 5 sorting strategies and keeps the best |
| **GA** | `ga.enabled` | `false` | Enables Phase 2 (Genetic Algorithm) |
| | `ga.population_size` | 60 | Number of chromosome orderings in the pool |
| | `ga.generations` | 600 | Number of evolution iterations |
| **SA** | `sa.initial_temperature` | 10000.0 | SA starting temperature |
| | `sa.cooling_rate` | 0.995 | Cooling coefficient $\alpha$ ($T_{k+1} = \alpha \cdot T_k$) |
| | `sa.position_attempts` | 64 | Number of random coordinate tries before systematic fallback |

---

## Input & Output JSON Formats

### Input Schema (`instance.json`)
```json
{
  "config": {
    "yard": { "width": 300, "depth": 150, "height": 1, "time_horizon": 120 }
  },
  "blocks": [
    {
      "id": "BLK-0001",
      "width": 9,
      "depth": 12,
      "height": 1,
      "weight": 166.0,
      "earliest_start": 32,
      "due_date": 51,
      "assembly_time": 12,
      "priority": 3,
      "crane_zone": null
    }
  ]
}
```

### Output Schema (`solution.json`)
```json
{
  "score": 0.4775,
  "placed_count": 100,
  "total_blocks": 100,
  "makespan": 72,
  "placements": [
    {
      "block_id": "BLK-0001",
      "x": 178,
      "y": 10,
      "z": 0,
      "start_time": 32,
      "rotated": false
    }
  ],
  "unplaced": []
}
```

---

## Supported Constraints

The solver guarantees that any generated solution is fully feasible by verifying the following:
1. **Overlap Exclusion:** No two blocks share a spatial cell $(x, y)$ during overlapping time slots.
2. **Bounds Compliance:** All placements fit inside $[0, W)$ and $[0, D)$ coordinates and complete before $T$.
3. **Time-Windows:** For each placed block $i$, $t_i \ge \text{earliest\_start}_i$ and $t_i + \text{assembly\_time}_i \le \text{due\_date}_i$.
4. **Floor Weight Capacity:** The sum of weights of all active blocks at time slot $t$ does not exceed `max_weight_tonnes`.
5. **Crane Zones:** If `crane_zone` is specified, the block's layout must reside entirely within the crane zone's coordinate rectangle.
