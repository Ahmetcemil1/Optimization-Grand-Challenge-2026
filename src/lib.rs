// Library crate — exports all modules for benchmarks and integration tests.
pub mod config;
pub mod model;
pub mod yard;
pub mod objective;
pub mod greedy;
pub mod sa;
pub mod ga;
pub mod io;
pub mod lns;

/// Support functions for benchmarks (not compiled in release binary).
pub mod bench_support {
    use rand::prelude::*;
    use rand::rngs::SmallRng;
    use crate::{config::Config, model::Block};

    pub fn make_test_blocks(n: usize, seed: u64) -> (Vec<Block>, Config) {
        let mut rng = SmallRng::seed_from_u64(seed);
        let mut cfg = Config::default();
        cfg.yard.width        = 200;
        cfg.yard.depth        = 100;
        cfg.yard.time_horizon = 100;
        cfg.sa.max_iterations       = 5_000;
        cfg.sa.iterations_per_temp  = 50;
        cfg.time_budget_secs        = 10.0;
        cfg.ga.enabled              = false;

        let blocks: Vec<Block> = (0..n).map(|i| {
            let w  = rng.gen_range(5u32..=20);
            let d  = rng.gen_range(5u32..=20);
            let at = rng.gen_range(3u32..=10);
            let es = rng.gen_range(0u32..50);
            let dd = (es + at + rng.gen_range(5u32..20)).min(100);
            Block {
                id:             format!("BLK-{i:04}"),
                width: w, depth: d, height: 1,
                weight:         50.0,
                earliest_start: es, due_date: dd,
                assembly_time:  at, priority: 1,
                crane_zone:     None,
            }
        }).collect();

        (blocks, cfg)
    }
}
