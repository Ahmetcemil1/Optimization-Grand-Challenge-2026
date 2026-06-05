use rand::prelude::*;
use rand::rngs::SmallRng;
use serde_json::json;
use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "gen_instance", about = "Generate a random OGC 2026 problem instance")]
struct Cli {
    #[arg(short = 'n', long, default_value = "50")]
    num_blocks: usize,
    #[arg(short = 'o', long, default_value = "instance.json")]
    output: PathBuf,
    #[arg(long, default_value = "42")]
    seed: u64,
    #[arg(long, default_value = "200")]
    yard_width: u32,
    #[arg(long, default_value = "100")]
    yard_depth: u32,
    #[arg(long, default_value = "100")]
    time_horizon: u32,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut rng = SmallRng::seed_from_u64(cli.seed);

    let mut blocks = Vec::new();
    for i in 0..cli.num_blocks {
        let width          = rng.gen_range(5u32..=30);
        let depth          = rng.gen_range(5u32..=30);
        let assembly_time  = rng.gen_range(3u32..=15);
        let earliest_start = rng.gen_range(0u32..(cli.time_horizon / 2));
        let slack          = rng.gen_range(5u32..=20);
        let due_date       = (earliest_start + assembly_time + slack).min(cli.time_horizon);

        blocks.push(json!({
            "id":             format!("BLK-{:04}", i + 1),
            "width":          width,
            "depth":          depth,
            "height":         1,
            "weight":         rng.gen_range(10.0f64..=500.0),
            "earliest_start": earliest_start,
            "due_date":       due_date,
            "assembly_time":  assembly_time,
            "priority":       rng.gen_range(1u32..=5),
        }));
    }

    let instance = json!({
        "config": {
            "yard": {
                "width":        cli.yard_width,
                "depth":        cli.yard_depth,
                "height":       1,
                "time_horizon": cli.time_horizon
            },
            "greedy":    { "allow_rotation": true, "sort_key": "volume" },
            "sa": {
                "initial_temperature": 10000.0,
                "final_temperature":   0.1,
                "cooling_rate":        0.995,
                "iterations_per_temp": 300,
                "max_iterations":      1000000
            },
            "ga": {
                "enabled": false, "population_size": 60, "generations": 600,
                "tournament_size": 3, "crossover_rate": 0.85,
                "mutation_rate": 0.05, "elitism_fraction": 0.10, "parallel": true
            },
            "objective": {
                "makespan": 0.40, "utilisation": 0.35,
                "tardiness": 0.20, "violation_penalty": 0.05
            },
            "seed": cli.seed,
            "time_budget_secs": 60.0
        },
        "blocks": blocks
    });

    std::fs::write(&cli.output, serde_json::to_string_pretty(&instance)?)?;
    println!("Generated {} blocks → {}", cli.num_blocks, cli.output.display());
    Ok(())
}
