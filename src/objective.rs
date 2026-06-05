use crate::config::ObjectiveWeights;
use crate::model::{Block, Solution};
use crate::yard::YardState;

/// Composite objective score ∈ [0, 1] — higher is better.
///
/// Score = w_util      * utilisation
///       + w_makespan  * (1 - normalised_makespan)
///       - w_tardiness * normalised_tardiness
///       - w_penalty   * violation_fraction
pub fn evaluate(
    sol:    &mut Solution,
    blocks: &[Block],
    yard:   &YardState,
    cfg:    &ObjectiveWeights,
) -> f64 {
    let horizon = yard.time_horizon as f64;

    // Utilisation
    let utilisation = yard.utilisation();

    // Makespan: latest finish time among placed blocks
    let makespan = sol.placed()
        .map(|p| p.finish_time(&blocks[p.block_idx]))
        .max()
        .unwrap_or(0);
    let norm_makespan = makespan as f64 / horizon;

    // Tardiness: sum of max(0, finish_time - due_date) over placed blocks
    let total_priority: f64 = blocks.iter().map(|b| b.priority as f64).sum();
    let tardiness: f64 = sol.placed().map(|p| {
        let b = &blocks[p.block_idx];
        let overshoot = p.finish_time(b).saturating_sub(b.due_date) as f64;
        overshoot * b.priority as f64
    }).sum();
    let norm_tardiness = if total_priority > 0.0 {
        tardiness / (total_priority * horizon)
    } else {
        0.0
    };

    // Coverage: fraction of blocks placed (weighted by priority)
    let placed_priority: f64 = sol.placed()
        .map(|p| blocks[p.block_idx].priority as f64)
        .sum();
    let coverage = if total_priority > 0.0 { placed_priority / total_priority } else { 0.0 };

    // Violation penalty: unplaced blocks
    let unplaced = sol.placements.iter().filter(|p| p.is_none()).count();
    let violation_frac = unplaced as f64 / blocks.len().max(1) as f64;

    let score = coverage * 0.30
        + cfg.utilisation * utilisation
        + cfg.makespan    * (1.0 - norm_makespan)
        - cfg.tardiness   * norm_tardiness
        - cfg.violation_penalty * violation_frac;

    sol.score        = score;
    sol.makespan     = makespan;
    sol.placed_count = sol.placed().count();

    score
}
