/// Large Neighbourhood Search — destroys k placed blocks, re-repairs with greedy.
///
/// LNS is far more effective than SA for increasing the placed block count
/// because it can rearrange entire groups simultaneously.
///
/// Pipeline:
///   1. Pick a random destroy set of `destroy_k` placed blocks.
///   2. Evict them from the yard.
///   3. Collect destroyed + all currently unplaced blocks.
///   4. Sort them by volume (descending) and greedily insert each one.
///   5. If more blocks are now placed (or score improved): keep.
///   6. Otherwise: revert with Metropolis probability.
use std::time::Instant;

use rand::prelude::*;
use rand::rngs::SmallRng;

use crate::config::Config;
use crate::model::{Block, Placement, Solution};
use crate::objective::evaluate;
use crate::yard::YardState;

/// Run Large Neighbourhood Search until time budget is exhausted.
///
/// Returns the best solution found.
pub fn lns(
    blocks:  &[Block],
    cfg:     &Config,
    initial: Solution,
    yard:    YardState,
) -> (Solution, YardState) {
    let budget = std::time::Duration::from_secs_f64(cfg.time_budget_secs);
    let clock  = Instant::now();

    let mut rng  = SmallRng::seed_from_u64(cfg.seed ^ 0xDEAD_BEEF);
    let mut yard = yard;
    let mut cur  = initial.clone();
    let mut best = initial;

    let n = blocks.len();

    // Adaptive destroy size: start at 10%, clamp to [3, 50]
    let mut destroy_k = (n / 10).clamp(3, 50);

    let mut iter        = 0usize;
    let mut no_improve  = 0usize;
    let mut temperature = cfg.sa.initial_temperature;
    let alpha           = cfg.sa.cooling_rate;

    while clock.elapsed() < budget {
        iter += 1;

        // ── Adaptively increase destroy_k when stuck ──────────────────────────
        if no_improve > 100 {
            destroy_k = (destroy_k + 1).min(n / 2);
            no_improve = 0;
        }

        let before_placed = cur.placed_count;
        let before_score  = cur.score;

        // ── Snapshot placed indices ────────────────────────────────────────────
        let placed_indices: Vec<usize> = cur.placements.iter()
            .enumerate()
            .filter_map(|(i, p)| p.as_ref().map(|_| i))
            .collect();

        if placed_indices.is_empty() { break; }

        // ── Destroy: evict k random placed blocks ─────────────────────────────
        let k = destroy_k.min(placed_indices.len());
        let destroy_set: Vec<usize> = placed_indices
            .choose_multiple(&mut rng, k)
            .cloned()
            .collect();

        // Save snapshots for revert
        let snapshots: Vec<Option<Placement>> = destroy_set.iter()
            .map(|&i| cur.placements[i].clone())
            .collect();

        for &idx in &destroy_set {
            if let Some(p) = cur.placements[idx].take() {
                yard.evict(&p, blocks);
            }
        }

        // ── Repair: collect all unplaced and re-insert greedily ───────────────
        let mut to_place: Vec<usize> = cur.placements.iter()
            .enumerate()
            .filter_map(|(i, p)| if p.is_none() { Some(i) } else { None })
            .collect();

        // Sort by volume descending
        to_place.sort_unstable_by(|&a, &b| {
            let va = (blocks[a].width as u64) * (blocks[a].depth as u64);
            let vb = (blocks[b].width as u64) * (blocks[b].depth as u64);
            vb.cmp(&va)
        });

        for &idx in &to_place {
            if !greedy_place_one(idx, &mut cur, &mut yard, blocks, cfg) {
                // Try with rotation reversed
                greedy_place_one_rotated(idx, &mut cur, &mut yard, blocks, cfg);
            }
        }

        // ── Evaluate and accept/reject ─────────────────────────────────────────
        let after_score = evaluate(&mut cur, blocks, &yard, &cfg.objective);
        let delta = after_score - before_score;

        let accept = if cur.placed_count > before_placed || delta >= 0.0 {
            true
        } else {
            // Metropolis for score degradations
            rng.gen::<f64>() < (delta / temperature).exp()
        };

        if accept {
            if cur.score > best.score {
                best = cur.clone();
                no_improve = 0;
                log::debug!(
                    "LNS iter={iter}: NEW BEST score={:.4}, placed={}/{}",
                    best.score, best.placed_count, n
                );
            } else {
                no_improve += 1;
            }
        } else {
            // Revert destroyed blocks
            for (i, &idx) in destroy_set.iter().enumerate() {
                cur.placements[idx] = snapshots[i].clone();
                if let Some(p) = &cur.placements[idx] {
                    yard.place_block(&blocks[idx], p);
                }
            }
            // Revert any newly placed blocks in to_place (except restored ones)
            let destroy_set_set: std::collections::HashSet<usize> =
                destroy_set.iter().cloned().collect();
            for &idx in &to_place {
                if destroy_set_set.contains(&idx) { continue; }
                if let Some(p) = cur.placements[idx].take() {
                    yard.evict(&p, blocks);
                }
            }
            evaluate(&mut cur, blocks, &yard, &cfg.objective);
            no_improve += 1;
        }

        temperature *= alpha;
        if temperature < cfg.sa.final_temperature { temperature = cfg.sa.initial_temperature; }
    }

    log::info!(
        "LNS finished: iters={iter}, best={:.4}, placed={}/{}",
        best.score, best.placed_count, n
    );

    (best, yard)
}

/// Greedy FFD: place one block using full row-major scan.
fn greedy_place_one(
    idx:    usize,
    sol:    &mut Solution,
    yard:   &mut YardState,
    blocks: &[Block],
    cfg:    &Config,
) -> bool {
    let b     = &blocks[idx];
    let t_min = b.earliest_start as usize;
    let t_max = b.latest_start()  as usize;
    if t_min > t_max { return false; }

    let (w, d) = if cfg.greedy.allow_rotation && b.width < b.depth {
        (b.depth as usize, b.width as usize)
    } else {
        (b.width as usize, b.depth as usize)
    };

    let rotated = cfg.greedy.allow_rotation && b.width < b.depth;

    if w > yard.width || d > yard.depth { return false; }

    for t in t_min..=t_max {
        for y in 0..=(yard.depth - d) {
            for x in 0..=(yard.width - w) {
                let p = Placement {
                    block_idx: idx, x: x as u32, y: y as u32, z: 0,
                    start_time: t as u32, rotated,
                };
                if yard.is_feasible_placement(b, &p) {
                    yard.place_block(b, &p);
                    sol.placements[idx] = Some(p);
                    return true;
                }
            }
        }
    }
    false
}

/// Greedy place with opposite rotation.
fn greedy_place_one_rotated(
    idx:    usize,
    sol:    &mut Solution,
    yard:   &mut YardState,
    blocks: &[Block],
    cfg:    &Config,
) -> bool {
    if !cfg.greedy.allow_rotation { return false; }

    let b     = &blocks[idx];
    let t_min = b.earliest_start as usize;
    let t_max = b.latest_start()  as usize;
    if t_min > t_max { return false; }

    let (w, d) = (b.depth as usize, b.width as usize);

    if w > yard.width || d > yard.depth { return false; }

    for t in t_min..=t_max {
        for y in 0..=(yard.depth - d) {
            for x in 0..=(yard.width - w) {
                let p = Placement {
                    block_idx: idx, x: x as u32, y: y as u32, z: 0,
                    start_time: t as u32, rotated: true,
                };
                if yard.is_feasible_placement(b, &p) {
                    yard.place_block(b, &p);
                    sol.placements[idx] = Some(p);
                    return true;
                }
            }
        }
    }
    false
}
