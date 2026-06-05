use std::time::Instant;

use rand::prelude::*;
use rand::rngs::SmallRng;

use crate::config::Config;
use crate::model::{Block, Placement, Solution};
use crate::objective::evaluate;
use crate::yard::YardState;

// ─────────────────────────────────────────────────────────────────────────────
//  Snapshot: stores old placement of one block for O(footprint×AT) true revert.
// ─────────────────────────────────────────────────────────────────────────────

struct Snapshot {
    block_idx:     usize,
    old_placement: Option<Placement>,
}

impl Snapshot {
    fn take(idx: usize, sol: &Solution) -> Self {
        Self { block_idx: idx, old_placement: sol.placements[idx].clone() }
    }

    fn revert(&self, sol: &mut Solution, yard: &mut YardState, blocks: &[Block]) {
        if let Some(cur) = &sol.placements[self.block_idx] {
            yard.evict(cur, blocks);
        }
        sol.placements[self.block_idx] = self.old_placement.clone();
        if let Some(old) = &self.old_placement {
            yard.place_block(&blocks[old.block_idx], old);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Move types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
enum Move {
    /// Move a placed block to a random new valid (x,y,t).
    Relocate(usize),
    /// Exchange positions of two placed blocks.
    Swap(usize, usize),
    /// Shift start_time of one block by ±Δ within its window.
    TimeShift(usize, i32),
    /// Try to place one unplaced block, optionally evicting a lower-priority block.
    PlaceUnplaced(usize),
}

// ─────────────────────────────────────────────────────────────────────────────
//  Public API
// ─────────────────────────────────────────────────────────────────────────────

pub fn simulated_annealing(
    blocks:  &[Block],
    cfg:     &Config,
    initial: Solution,
    yard:    YardState,
) -> (Solution, YardState) {
    let budget = std::time::Duration::from_secs_f64(cfg.time_budget_secs);
    let clock  = Instant::now();
    let sa     = &cfg.sa;

    let mut rng  = SmallRng::seed_from_u64(cfg.seed);
    let mut yard = yard;
    let mut cur  = initial.clone();
    let mut best = initial;

    let mut temp = sa.initial_temperature;
    let mut iter = 0usize;

    while temp > sa.final_temperature
        && iter < sa.max_iterations
        && clock.elapsed() < budget
    {
        for _ in 0..sa.iterations_per_temp {
            iter += 1;

            let mv = pick_move(&cur, blocks, &mut rng);
            let (snaps, delta) = apply_move(&mv, &mut cur, &mut yard, blocks, cfg, &mut rng);

            let accept = if delta >= 0.0 {
                true
            } else {
                rng.gen::<f64>() < (delta / temp).exp()
            };

            if accept {
                if cur.score > best.score {
                    best = cur.clone();
                }
            } else {
                for snap in snaps.iter().rev() {
                    snap.revert(&mut cur, &mut yard, blocks);
                }
                evaluate(&mut cur, blocks, &yard, &cfg.objective);
            }
        }

        temp *= sa.cooling_rate;
    }

    log::info!(
        "SA finished: iters={iter}, temp={temp:.4}, best={:.4}, placed={}/{}",
        best.score, best.placed_count, blocks.len()
    );

    (best, yard)
}

// ─────────────────────────────────────────────────────────────────────────────
//  Move selection — weighted: 30% Relocate, 20% Swap, 20% TimeShift, 30% Place
// ─────────────────────────────────────────────────────────────────────────────

fn pick_move(sol: &Solution, blocks: &[Block], rng: &mut SmallRng) -> Move {
    let placed: Vec<usize> = sol.placements.iter()
        .enumerate()
        .filter_map(|(i, p)| p.as_ref().map(|_| i))
        .collect();

    let unplaced: Vec<usize> = sol.placements.iter()
        .enumerate()
        .filter_map(|(i, p)| if p.is_none() { Some(i) } else { None })
        .collect();

    // If many unplaced, bias heavily toward PlaceUnplaced
    let has_unplaced = !unplaced.is_empty();
    let has_placed   = !placed.is_empty();

    let r: u8 = if has_unplaced && has_placed {
        // 40% PlaceUnplaced when blocks are unplaced
        let x: u8 = rng.gen_range(0..10);
        if x < 4 { 3 } else if x < 6 { 0 } else if x < 8 { 1 } else { 2 }
    } else if has_unplaced {
        3
    } else {
        rng.gen_range(0..3)
    };

    match r {
        0 if has_placed => Move::Relocate(*placed.choose(rng).unwrap()),
        1 if placed.len() >= 2 => {
            let a = *placed.choose(rng).unwrap();
            let b = loop {
                let b = *placed.choose(rng).unwrap();
                if b != a { break b; }
            };
            Move::Swap(a, b)
        }
        2 if has_placed => {
            let idx   = *placed.choose(rng).unwrap();
            let slack = blocks[idx].slack() as i32;
            if slack == 0 { Move::Relocate(idx) }
            else { Move::TimeShift(idx, rng.gen_range(-slack..=slack)) }
        }
        3 if has_unplaced => Move::PlaceUnplaced(*unplaced.choose(rng).unwrap()),
        _ => {
            if has_placed {
                Move::Relocate(*placed.choose(rng).unwrap())
            } else {
                Move::PlaceUnplaced(*unplaced.choose(rng).unwrap())
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Move application
// ─────────────────────────────────────────────────────────────────────────────

fn apply_move(
    mv:     &Move,
    sol:    &mut Solution,
    yard:   &mut YardState,
    blocks: &[Block],
    cfg:    &Config,
    rng:    &mut SmallRng,
) -> (Vec<Snapshot>, f64) {
    let before = sol.score;

    let snaps = match mv {
        Move::Relocate(idx)      => do_relocate(*idx, sol, yard, blocks, cfg, rng),
        Move::Swap(a, b)         => do_swap(*a, *b, sol, yard, blocks),
        Move::TimeShift(idx, d)  => do_time_shift(*idx, *d, sol, yard, blocks),
        Move::PlaceUnplaced(idx) => do_place_unplaced(*idx, sol, yard, blocks, cfg, rng),
    };

    let after = evaluate(sol, blocks, yard, &cfg.objective);
    (snaps, after - before)
}

// ─────────────────────────────────────────────────────────────────────────────
//  Relocate
// ─────────────────────────────────────────────────────────────────────────────

fn do_relocate(
    idx:    usize,
    sol:    &mut Solution,
    yard:   &mut YardState,
    blocks: &[Block],
    cfg:    &Config,
    rng:    &mut SmallRng,
) -> Vec<Snapshot> {
    let snap = Snapshot::take(idx, sol);

    if let Some(p) = &snap.old_placement {
        yard.evict(p, blocks);
    }
    sol.placements[idx] = None;

    try_place_random(idx, sol, yard, blocks, cfg, rng, 64);
    vec![snap]
}

// ─────────────────────────────────────────────────────────────────────────────
//  Place unplaced — core improvement operator
//
//  Steps:
//   1. Try placing target block in 64 random positions directly.
//   2. If that fails, pick a random lower-priority placed block, evict it,
//      try placing the target, then try to re-place the evicted block.
//   3. If re-placement fails, evicted block stays unplaced (SA may reject this).
// ─────────────────────────────────────────────────────────────────────────────

fn do_place_unplaced(
    target: usize,
    sol:    &mut Solution,
    yard:   &mut YardState,
    blocks: &[Block],
    cfg:    &Config,
    rng:    &mut SmallRng,
) -> Vec<Snapshot> {
    // Fast path: direct placement
    let snap_target = Snapshot::take(target, sol);
    let placed = try_place_random(target, sol, yard, blocks, cfg, rng, 64);

    if placed {
        return vec![snap_target];
    }

    // Evict a lower-priority placed block to make room
    let candidates: Vec<usize> = sol.placements.iter()
        .enumerate()
        .filter_map(|(i, p)| {
            if p.is_some() && blocks[i].priority < blocks[target].priority {
                Some(i)
            } else {
                None
            }
        })
        .collect();

    if candidates.is_empty() {
        return vec![snap_target];
    }

    let victim = *candidates.choose(rng).unwrap();
    let snap_victim = Snapshot::take(victim, sol);

    if let Some(p) = &snap_victim.old_placement {
        yard.evict(p, blocks);
    }
    sol.placements[victim] = None;

    // Try placing target in the freed space + random
    let target_placed = try_place_random(target, sol, yard, blocks, cfg, rng, 128);

    if target_placed {
        // Try to re-place victim
        try_place_random(victim, sol, yard, blocks, cfg, rng, 64);
    } else {
        // Could not place target even after eviction — revert victim immediately
        if let Some(old) = &snap_victim.old_placement {
            yard.place_block(&blocks[old.block_idx], old);
        }
        sol.placements[victim] = snap_victim.old_placement.clone();
    }

    // Note: snap_victim is included so SA can revert both if it rejects.
    vec![snap_target, snap_victim]
}

// ─────────────────────────────────────────────────────────────────────────────
//  Swap
// ─────────────────────────────────────────────────────────────────────────────

fn do_swap(
    a_idx:  usize,
    b_idx:  usize,
    sol:    &mut Solution,
    yard:   &mut YardState,
    blocks: &[Block],
) -> Vec<Snapshot> {
    let snap_a = Snapshot::take(a_idx, sol);
    let snap_b = Snapshot::take(b_idx, sol);

    let pa = match snap_a.old_placement.clone() { Some(p) => p, None => return vec![snap_a, snap_b] };
    let pb = match snap_b.old_placement.clone() { Some(p) => p, None => return vec![snap_a, snap_b] };

    yard.evict(&pa, blocks);
    yard.evict(&pb, blocks);

    let ba = &blocks[a_idx];
    let bb = &blocks[b_idx];

    // Block A → B's old position
    let pa_new = Placement { block_idx: a_idx, x: pb.x, y: pb.y, z: 0, start_time: pb.start_time, rotated: pa.rotated };
    let pb_new = Placement { block_idx: b_idx, x: pa.x, y: pa.y, z: 0, start_time: pa.start_time, rotated: pb.rotated };

    let a_feasible = ba.earliest_start <= pb_new.start_time
        && pb_new.start_time + ba.assembly_time <= ba.due_date
        && yard.is_feasible_placement(ba, &pa_new);

    if a_feasible {
        yard.place_block(ba, &pa_new);
        sol.placements[a_idx] = Some(pa_new);

        let b_feasible = bb.earliest_start <= pb_new.start_time
            && pb_new.start_time + bb.assembly_time <= bb.due_date
            && yard.is_feasible_placement(bb, &pb_new);

        if b_feasible {
            yard.place_block(bb, &pb_new);
            sol.placements[b_idx] = Some(pb_new);
            return vec![snap_a, snap_b];
        }

        // B could not move — undo A
        yard.evict(&sol.placements[a_idx].as_ref().unwrap().clone(), blocks);
        sol.placements[a_idx] = None;
    }

    // Restore originals
    yard.place_block(ba, &pa);
    yard.place_block(bb, &pb);
    sol.placements[a_idx] = Some(pa);
    sol.placements[b_idx] = Some(pb);
    vec![snap_a, snap_b]
}

// ─────────────────────────────────────────────────────────────────────────────
//  TimeShift
// ─────────────────────────────────────────────────────────────────────────────

fn do_time_shift(
    idx:    usize,
    delta:  i32,
    sol:    &mut Solution,
    yard:   &mut YardState,
    blocks: &[Block],
) -> Vec<Snapshot> {
    let snap = Snapshot::take(idx, sol);
    let old  = match snap.old_placement.clone() { Some(p) => p, None => return vec![snap] };
    let b    = &blocks[idx];
    let new_t = old.start_time as i32 + delta;

    if new_t < b.earliest_start as i32 || new_t > b.latest_start() as i32 {
        return vec![snap];
    }

    yard.evict(&old, blocks);
    sol.placements[idx] = None;

    let new_p = Placement { start_time: new_t as u32, ..old.clone() };

    if yard.is_feasible_placement(b, &new_p) {
        yard.place_block(b, &new_p);
        sol.placements[idx] = Some(new_p);
    } else {
        yard.place_block(b, &old);
        sol.placements[idx] = Some(old);
    }

    vec![snap]
}

// ─────────────────────────────────────────────────────────────────────────────
//  Helper: try up to `attempts` random positions for a block.
//  Returns true if placed successfully.
// ─────────────────────────────────────────────────────────────────────────────

fn try_place_random(
    idx:      usize,
    sol:      &mut Solution,
    yard:     &mut YardState,
    blocks:   &[Block],
    cfg:      &Config,
    rng:      &mut SmallRng,
    attempts: usize,
) -> bool {
    let b     = &blocks[idx];
    let t_min = b.earliest_start as usize;
    let t_max = b.latest_start()  as usize;
    if t_min > t_max { return false; }

    for _ in 0..attempts {
        let rotated = cfg.greedy.allow_rotation && rng.gen_bool(0.5);
        let w  = if rotated { b.depth } else { b.width } as usize;
        let d  = if rotated { b.width } else { b.depth } as usize;

        if w > yard.width || d > yard.depth { continue; }

        let x = rng.gen_range(0..=(yard.width  - w));
        let y = rng.gen_range(0..=(yard.depth  - d));
        let t = rng.gen_range(t_min..=t_max);

        let candidate = crate::model::Placement {
            block_idx: idx,
            x: x as u32, y: y as u32, z: 0,
            start_time: t as u32,
            rotated,
        };

        if yard.is_feasible_placement(b, &candidate) {
            yard.place_block(b, &candidate);
            sol.placements[idx] = Some(candidate);
            return true;
        }
    }

    // FALLBACK: Systematic First-Fit scan to guarantee placement if a slot exists
    for &rotated in &[false, true] {
        if rotated && !cfg.greedy.allow_rotation { continue; }
        let w  = if rotated { b.depth } else { b.width } as usize;
        let d  = if rotated { b.width } else { b.depth } as usize;

        if w > yard.width || d > yard.depth { continue; }

        for t in t_min..=t_max {
            for y in 0..=(yard.depth - d) {
                for x in 0..=(yard.width - w) {
                    let candidate = crate::model::Placement {
                        block_idx: idx,
                        x: x as u32, y: y as u32, z: 0,
                        start_time: t as u32,
                        rotated,
                    };
                    if yard.is_feasible_placement(b, &candidate) {
                        yard.place_block(b, &candidate);
                        sol.placements[idx] = Some(candidate);
                        return true;
                    }
                }
            }
        }
    }

    false
}
