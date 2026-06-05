use crate::config::{CraneZone, YardConfig};
use crate::model::{Block, Placement};

/// 3-D occupancy grid: grid[t * D * W + y * W + x] = block_idx+1 (0=empty).
///
/// Also tracks:
///   - total simultaneous weight per time slot (for floor load limit)
///   - crane zone boundaries (blocks with crane_zone must fit inside the zone)
pub struct YardState {
    pub width:        usize,
    pub depth:        usize,
    #[allow(dead_code)]
    pub height:       usize,
    pub time_horizon: usize,
    grid:             Vec<u32>,      // occupancy: 0=empty, n+1=block n
    // Per-time-slot total weight of blocks occupying the yard.
    slot_weight:      Vec<f64>,
    max_weight:       f64,
    crane_zones:      Vec<CraneZone>,
}

impl YardState {
    pub fn new(cfg: &YardConfig) -> Self {
        let w = cfg.width        as usize;
        let d = cfg.depth        as usize;
        let h = cfg.height       as usize;
        let t = cfg.time_horizon as usize;
        Self {
            width: w, depth: d, height: h, time_horizon: t,
            grid:         vec![0u32; t * d * w],
            slot_weight:  vec![0.0;  t],
            max_weight:   cfg.max_weight_tonnes,
            crane_zones:  cfg.crane_zones.clone(),
        }
    }

    #[inline]
    fn idx(&self, x: usize, y: usize, t: usize) -> usize {
        t * self.depth * self.width + y * self.width + x
    }

    // ── Core grid operations ──────────────────────────────────────────────────

    pub fn can_place(&self, x: usize, y: usize, t: usize, w: usize, d: usize, at: usize) -> bool {
        if x + w > self.width || y + d > self.depth || t + at > self.time_horizon {
            return false;
        }
        for ti in t..t + at {
            for yi in y..y + d {
                for xi in x..x + w {
                    if self.grid[self.idx(xi, yi, ti)] != 0 {
                        return false;
                    }
                }
            }
        }
        true
    }

    pub fn place(&mut self, block_idx: usize, x: usize, y: usize, t: usize,
                 w: usize, d: usize, at: usize) {
        let tag = (block_idx + 1) as u32;
        for ti in t..t + at {
            for yi in y..y + d {
                for xi in x..x + w {
                    let i = self.idx(xi, yi, ti);
                    self.grid[i] = tag;
                }
            }
        }
    }

    pub fn remove(&mut self, x: usize, y: usize, t: usize, w: usize, d: usize, at: usize) {
        for ti in t..t + at {
            for yi in y..y + d {
                for xi in x..x + w {
                    let i = self.idx(xi, yi, ti);
                    self.grid[i] = 0;
                }
            }
        }
    }

    // ── Constraint-aware helpers ──────────────────────────────────────────────

    /// Check spatial + weight + crane_zone constraints.
    pub fn is_feasible_placement(&self, block: &Block, p: &Placement) -> bool {
        let w  = p.eff_width(block)  as usize;
        let d  = p.eff_depth(block)  as usize;
        let at = block.assembly_time as usize;
        let x  = p.x  as usize;
        let y  = p.y  as usize;
        let t  = p.start_time as usize;

        // Boundary + time window
        if !self.can_place(x, y, t, w, d, at) { return false; }
        if t < block.earliest_start as usize   { return false; }
        if t + at > block.due_date  as usize   { return false; }

        // Weight constraint: check no time slot exceeds max
        if self.max_weight < f64::MAX {
            for ti in t..t + at {
                if self.slot_weight[ti] + block.weight > self.max_weight {
                    return false;
                }
            }
        }

        // Crane zone constraint
        if let Some(zone_id) = block.crane_zone {
            if !self.inside_crane_zone(zone_id, x, y, x + w, y + d) {
                return false;
            }
        }

        true
    }

    fn inside_crane_zone(&self, zone_id: u32, x0: usize, y0: usize, x1: usize, y1: usize) -> bool {
        for z in &self.crane_zones {
            if z.zone_id == zone_id {
                return x0 >= z.x_min as usize
                    && x1 <= z.x_max as usize
                    && y0 >= z.y_min as usize
                    && y1 <= z.y_max as usize;
            }
        }
        // Zone not defined — treat as unconstrained
        true
    }

    /// Place a block and update weight tracking.
    pub fn place_block(&mut self, block: &Block, p: &Placement) {
        let w  = p.eff_width(block)  as usize;
        let d  = p.eff_depth(block)  as usize;
        let at = block.assembly_time as usize;
        let x  = p.x  as usize;
        let y  = p.y  as usize;
        let t  = p.start_time as usize;

        self.place(p.block_idx, x, y, t, w, d, at);
        for ti in t..t + at {
            self.slot_weight[ti] += block.weight;
        }
    }

    /// Remove a block and update weight tracking.
    pub fn evict(&mut self, p: &Placement, blocks: &[Block]) {
        let block = &blocks[p.block_idx];
        let w  = p.eff_width(block)  as usize;
        let d  = p.eff_depth(block)  as usize;
        let at = block.assembly_time as usize;
        let x  = p.x  as usize;
        let y  = p.y  as usize;
        let t  = p.start_time as usize;

        self.remove(x, y, t, w, d, at);
        for ti in t..t + at {
            self.slot_weight[ti] = (self.slot_weight[ti] - block.weight).max(0.0);
        }
    }

    /// Try to place p; returns true if successful.
    pub fn try_place(&mut self, p: &Placement, blocks: &[Block]) -> bool {
        let block = &blocks[p.block_idx];
        if self.is_feasible_placement(block, p) {
            self.place_block(block, p);
            true
        } else {
            false
        }
    }

    /// Fraction of (cells × time_horizon) occupied.
    pub fn utilisation(&self) -> f64 {
        let total = (self.width * self.depth * self.time_horizon) as f64;
        let used  = self.grid.iter().filter(|&&v| v != 0).count() as f64;
        used / total
    }

    #[allow(dead_code)]
    pub fn rebuild(&mut self, placements: &[Option<Placement>], blocks: &[Block]) {
        self.grid.fill(0);
        self.slot_weight.fill(0.0);
        for p in placements.iter().flatten() {
            self.try_place(p, blocks);
        }
    }
}
