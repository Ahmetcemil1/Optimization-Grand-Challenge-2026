use rayon::prelude::*;
use rand::prelude::*;
use rand::rngs::SmallRng;

use crate::config::Config;
use crate::model::{Block, Placement, Solution, sorted_indices, SortKey};
use crate::objective::evaluate;
use crate::yard::YardState;

/// Individual in the GA population: a permutation of block indices.
/// Each permutation is decoded greedily into a placement.
type Chromosome = Vec<usize>;

/// Genetic Algorithm solver (optional, enabled via config).
///
/// Each chromosome encodes a block-ordering permutation.
/// Decoding: greedy FFD using that order → Solution.
/// Fitness: composite objective score.
///
/// Operators:
///   Selection  — tournament (size k)
///   Crossover  — Order Crossover (OX)
///   Mutation   — random swap of two gene positions
///
/// Complexity: O(P × G × n² × W × D) where P=population, G=generations.
pub fn genetic_algorithm(blocks: &[Block], cfg: &Config) -> (Solution, YardState) {
    let ga    = &cfg.ga;
    let _n     = blocks.len();
    let mut rng = SmallRng::seed_from_u64(cfg.seed);

    // ── Initialise population ─────────────────────────────────────────────
    let base_order = sorted_indices(blocks, SortKey::Volume);
    let mut pop: Vec<Chromosome> = (0..ga.population_size)
        .map(|_| {
            let mut chrom = base_order.clone();
            chrom.shuffle(&mut rng);
            chrom
        })
        .collect();

    // Elitism count
    let elite_n = ((ga.population_size as f64 * ga.elitism_fraction) as usize).max(1);

    let mut best_sol: Option<Solution>   = None;
    let mut best_yard: Option<YardState> = None;

    for gen in 0..ga.generations {
        // ── Evaluate fitness ─────────────────────────────────────────────
        let evaluated: Vec<(f64, usize)> = if ga.parallel {
            pop.par_iter()
                .enumerate()
                .map(|(i, chrom)| {
                    let (sol, _yard) = decode(chrom, blocks, cfg);
                    let score = sol.score;
                    (score, i)
                })
                .collect()
        } else {
            pop.iter()
                .enumerate()
                .map(|(i, chrom)| {
                    let (sol, _) = decode(chrom, blocks, cfg);
                    (sol.score, i)
                })
                .collect()
        };

        // Sort by fitness descending
        let mut ranked = evaluated.clone();
        ranked.sort_unstable_by(|a, b| b.0.partial_cmp(&a.0).unwrap());

        // Track global best
        {
            let (best_score, best_idx) = ranked[0];
            let (s, y) = decode(&pop[best_idx], blocks, cfg);
            if best_sol.as_ref().map_or(true, |b| best_score > b.score) {
                best_sol  = Some(s);
                best_yard = Some(y);
            }
        }

        if gen % 50 == 0 {
            log::info!("GA gen={gen}, best={:.4}", ranked[0].0);
        }

        // ── Elitism: preserve top individuals ────────────────────────────
        let mut new_pop: Vec<Chromosome> = ranked[..elite_n]
            .iter()
            .map(|&(_, i)| pop[i].clone())
            .collect();

        // ── Breed remainder ───────────────────────────────────────────────
        while new_pop.len() < ga.population_size {
            let p1 = tournament_select(&pop, &ranked, ga.tournament_size, &mut rng);
            let p2 = tournament_select(&pop, &ranked, ga.tournament_size, &mut rng);

            let child = if rng.gen::<f64>() < ga.crossover_rate {
                order_crossover(p1, p2, &mut rng)
            } else {
                p1.clone()
            };

            let child = mutate(child, ga.mutation_rate, &mut rng);
            new_pop.push(child);
        }

        pop = new_pop;
    }

    best_sol
        .map(|s| {
            let y = best_yard.unwrap();
            (s, y)
        })
        .unwrap_or_else(|| {
            let y = YardState::new(&cfg.yard);
            let mut s = Solution { placements: vec![None; blocks.len()], ..Default::default() };
            evaluate(&mut s, blocks, &y, &cfg.objective);
            (s, y)
        })
}

// ─────────────────────────────────────────────────────────────────────────────
//  Chromosome decoding
// ─────────────────────────────────────────────────────────────────────────────

fn decode(chrom: &Chromosome, blocks: &[Block], cfg: &Config) -> (Solution, YardState) {
    let mut yard = YardState::new(&cfg.yard);
    let mut placements: Vec<Option<Placement>> = vec![None; blocks.len()];

    for &idx in chrom {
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
                        if yard.can_place(x, y, t, w, d, at) {
                            yard.place(idx, x, y, t, w, d, at);
                            placements[idx] = Some(Placement {
                                block_idx: idx,
                                x: x as u32, y: y as u32, z: 0,
                                start_time: t as u32,
                                rotated,
                            });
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

// ─────────────────────────────────────────────────────────────────────────────
//  Genetic operators
// ─────────────────────────────────────────────────────────────────────────────

fn tournament_select<'a>(
    pop:    &'a [Chromosome],
    ranked: &[(f64, usize)],
    k:      usize,
    rng:    &mut SmallRng,
) -> &'a Chromosome {
    let winner = (0..k)
        .map(|_| ranked[rng.gen_range(0..ranked.len())])
        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
        .map(|(_, i)| i)
        .unwrap_or(0);
    &pop[winner]
}

/// Order Crossover (OX): preserves relative order from both parents.
fn order_crossover(p1: &Chromosome, p2: &Chromosome, rng: &mut SmallRng) -> Chromosome {
    let n    = p1.len();
    let a    = rng.gen_range(0..n);
    let b    = rng.gen_range(0..n);
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };

    let mut child: Vec<usize> = vec![usize::MAX; n];
    let segment: Vec<usize>   = p1[lo..=hi].to_vec();

    for i in lo..=hi {
        child[i] = p1[i];
    }

    let remaining: Vec<usize> = p2.iter()
        .copied()
        .filter(|g| !segment.contains(g))
        .collect();

    let mut ri = 0;
    for i in (hi + 1..n).chain(0..lo) {
        child[i] = remaining[ri];
        ri += 1;
    }
    child
}

/// Swap mutation: randomly exchanges two positions.
fn mutate(mut chrom: Chromosome, rate: f64, rng: &mut SmallRng) -> Chromosome {
    if rng.gen::<f64>() < rate {
        let n = chrom.len();
        let i = rng.gen_range(0..n);
        let j = rng.gen_range(0..n);
        chrom.swap(i, j);
    }
    chrom
}
