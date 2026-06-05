use crate::config::Config;
use crate::model::{Block, Placement, Solution, SortKey, sorted_indices};
use crate::objective::evaluate;
use crate::yard::YardState;

/// First-Fit Decreasing greedy — constraint-aware (weight + crane zone).
///
/// If `cfg.greedy.multi_start` is true, runs with all 5 sort orderings
/// in parallel (sequentially) and returns the best result.
///
/// Complexity: O(K × n² × W × D × T) where K = number of sort keys tried.
pub fn greedy_ffd(blocks: &[Block], cfg: &Config) -> (Solution, YardState) {
    if cfg.greedy.multi_start {
        let keys = ["volume", "area", "longest_side", "weight", "slack"];
        let mut best_sol:  Option<Solution>   = None;
        let mut best_yard: Option<YardState>  = None;

        for key in keys {
            let mut cfg2 = cfg.clone();
            cfg2.greedy.sort_key  = key.to_string();
            cfg2.greedy.multi_start = false;       // avoid infinite recursion
            let (sol, yard) = single_greedy(blocks, &cfg2);
            if best_sol.as_ref().map_or(true, |b: &Solution| sol.score > b.score) {
                best_sol  = Some(sol);
                best_yard = Some(yard);
            }
        }

        (best_sol.unwrap(), best_yard.unwrap())
    } else {
        single_greedy(blocks, cfg)
    }
}

fn single_greedy(blocks: &[Block], cfg: &Config) -> (Solution, YardState) {
    let key   = SortKey::from_str(&cfg.greedy.sort_key);
    let order = sorted_indices(blocks, key);

    let mut yard = YardState::new(&cfg.yard);
    let mut placements: Vec<Option<Placement>> = vec![None; blocks.len()];

    for &idx in &order {
        let b = &blocks[idx];
        if b.assembly_time == 0 { continue; }

        let t_min = b.earliest_start as usize;
        let t_max = b.latest_start() as usize;
        if t_min > t_max { continue; }

        let rotations: &[bool] = if cfg.greedy.allow_rotation { &[false, true] } else { &[false] };

        'rot: for &rotated in rotations {
            let w  = if rotated { b.depth } else { b.width } as usize;
            let d  = if rotated { b.width } else { b.depth } as usize;
            let at = b.assembly_time as usize;

            if w > yard.width || d > yard.depth { continue; }

            let x_max = yard.width  - w;
            let y_max = yard.depth  - d;

            for t in t_min..=t_max {
                for y in 0..=y_max {
                    for x in 0..=x_max {
                        let candidate = Placement {
                            block_idx: idx,
                            x: x as u32, y: y as u32, z: 0,
                            start_time: t as u32,
                            rotated,
                        };
                        if yard.is_feasible_placement(b, &candidate) {
                            yard.place_block(b, &candidate);
                            placements[idx] = Some(candidate);
                            break 'rot;
                        }
                    }
                }
            }
        }
    }

    let mut sol = Solution { placements, ..Default::default() };
    evaluate(&mut sol, blocks, &yard, &cfg.objective);
    (sol, yard)
}
