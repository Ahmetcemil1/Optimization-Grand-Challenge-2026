use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;
use log::info;

mod config;
mod model;
mod yard;
mod objective;
mod greedy;
mod sa;
mod ga;
mod io;
mod lns;

use config::Config;

#[derive(Parser, Debug)]
#[command(
    name    = "shipyard_optimizer",
    about   = "OGC 2026 – Grand Shipyard Puzzle solver (FFD + SA + GA)",
    version = "0.1.0",
)]
struct Cli {
    /// Path to the JSON problem instance file.
    #[arg(short = 'i', long, value_name = "FILE")]
    input: PathBuf,

    /// Path for the JSON solution output file.
    #[arg(short = 'o', long, default_value = "solution.json", value_name = "FILE")]
    output: PathBuf,

    /// Path to a JSON config file (overrides built-in defaults).
    #[arg(short = 'c', long, value_name = "FILE")]
    config: Option<PathBuf>,

    /// Dump default config to file and exit.
    #[arg(long)]
    dump_config: Option<PathBuf>,

    /// Skip SA refinement (greedy-only, much faster).
    #[arg(long)]
    greedy_only: bool,

    /// Enable Genetic Algorithm phase (after greedy, before SA).
    #[arg(long)]
    enable_ga: bool,

    /// Time budget in seconds (overrides config value).
    #[arg(long)]
    time_budget: Option<f64>,

    /// Random seed (overrides config).
    #[arg(long)]
    seed: Option<u64>,

    /// Log level: error | warn | info | debug | trace.
    #[arg(long, default_value = "info")]
    log_level: String,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // Initialise logger
    std::env::set_var("RUST_LOG", &cli.log_level);
    env_logger::init();

    // Dump default config and exit if requested
    if let Some(path) = &cli.dump_config {
        io::write_default_config(path)?;
        println!("Default config written to {}", path.display());
        return Ok(());
    }

    // ── Load config ───────────────────────────────────────────────────────────
    let mut cfg: Config = if let Some(p) = &cli.config {
        io::load_config(p)?
    } else {
        Config::default()
    };

    // ── Load problem instance ─────────────────────────────────────────────────
    let (blocks, file_cfg) = io::load_input(&cli.input)?;
    // File-embedded config fills defaults (only when no explicit config file given)
    if let Some(fc) = file_cfg {
        if cli.config.is_none() { cfg = fc; }
    }

    // CLI flags override everything (applied last)
    if let Some(t) = cli.time_budget { cfg.time_budget_secs = t; }
    if let Some(s) = cli.seed        { cfg.seed             = s; }
    if cli.enable_ga                 { cfg.ga.enabled        = true; }

    info!(
        "Loaded {} blocks | yard {}×{} | horizon {} | budget {:.0}s",
        blocks.len(), cfg.yard.width, cfg.yard.depth,
        cfg.yard.time_horizon, cfg.time_budget_secs
    );

    let total_start = Instant::now();

    // ── Phase 1: Greedy FFD ───────────────────────────────────────────────────
    info!("Phase 1: Greedy FFD ({})…", cfg.greedy.sort_key);
    let (greedy_sol, greedy_yard) = greedy::greedy_ffd(&blocks, &cfg);
    info!(
        "Greedy: placed={}/{}, score={:.4}, makespan={}, t={:.2}s",
        greedy_sol.placed_count, blocks.len(),
        greedy_sol.score, greedy_sol.makespan,
        total_start.elapsed().as_secs_f64()
    );

    if cli.greedy_only {
        io::write_output(&cli.output, &greedy_sol, &blocks)?;
        info!("Output written to {}", cli.output.display());
        return Ok(());
    }

    // ── Phase 2: GA (optional) ────────────────────────────────────────────────
    let (phase2_sol, phase2_yard) = if cfg.ga.enabled {
        info!("Phase 2: Genetic Algorithm (pop={}, gen={})…", cfg.ga.population_size, cfg.ga.generations);
        let (ga_sol, ga_yard) = ga::genetic_algorithm(&blocks, &cfg);
        info!(
            "GA: placed={}/{}, score={:.4}, t={:.2}s",
            ga_sol.placed_count, blocks.len(),
            ga_sol.score, total_start.elapsed().as_secs_f64()
        );
        // Keep best between greedy and GA
        if ga_sol.score > greedy_sol.score {
            (ga_sol, ga_yard)
        } else {
            (greedy_sol, greedy_yard)
        }
    } else {
        (greedy_sol, greedy_yard)
    };

    // ── Phase 3: Simulated Annealing ──────────────────────────────────────────
    let elapsed = total_start.elapsed().as_secs_f64();
    let sa_budget = ((cfg.time_budget_secs - elapsed) / 2.0).max(1.0);
    info!(
        "Phase 3: Simulated Annealing (T0={}, α={}, budget={:.2}s)…",
        cfg.sa.initial_temperature, cfg.sa.cooling_rate, sa_budget
    );
    let mut sa_cfg = cfg.clone();
    sa_cfg.time_budget_secs = sa_budget;
    let (sa_sol, sa_yard) = sa::simulated_annealing(&blocks, &sa_cfg, phase2_sol, phase2_yard);
    info!(
        "SA completed: placed={}/{}, score={:.4}",
        sa_sol.placed_count, blocks.len(), sa_sol.score
    );

    // ── Phase 4: Large Neighbourhood Search (LNS) ─────────────────────────────
    let elapsed = total_start.elapsed().as_secs_f64();
    let lns_budget = (cfg.time_budget_secs - elapsed).max(1.0);
    info!(
        "Phase 4: Large Neighbourhood Search (destroy_k adaptive, budget={:.2}s)…",
        lns_budget
    );
    let mut lns_cfg = cfg.clone();
    lns_cfg.time_budget_secs = lns_budget;
    let (final_sol, _final_yard) = lns::lns(&blocks, &lns_cfg, sa_sol, sa_yard);
    info!(
        "LNS completed: placed={}/{}, score={:.4}, total_t={:.2}s",
        final_sol.placed_count, blocks.len(),
        final_sol.score, total_start.elapsed().as_secs_f64()
    );

    // ── Write output ──────────────────────────────────────────────────────────
    io::write_output(&cli.output, &final_sol, &blocks)?;
    info!("Solution written to {}", cli.output.display());

    Ok(())
}
