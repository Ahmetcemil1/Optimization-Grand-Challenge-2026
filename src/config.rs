use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
//  Yard geometry + constraints
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YardConfig {
    pub width:              u32,
    pub depth:              u32,
    pub height:             u32,
    pub time_horizon:       u32,
    /// Maximum total weight (tonnes) the yard floor can bear simultaneously.
    #[serde(default = "default_max_weight")]
    pub max_weight_tonnes:  f64,
    /// Crane zones: list of (zone_id, x_min, x_max, y_min, y_max).
    #[serde(default)]
    pub crane_zones:        Vec<CraneZone>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CraneZone {
    pub zone_id: u32,
    pub x_min:   u32,
    pub x_max:   u32,
    pub y_min:   u32,
    pub y_max:   u32,
}

fn default_max_weight() -> f64 { f64::MAX }

impl Default for YardConfig {
    fn default() -> Self {
        Self {
            width: 200, depth: 100, height: 1,
            time_horizon: 100,
            max_weight_tonnes: f64::MAX,
            crane_zones: vec![],
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Greedy
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GreedyConfig {
    pub allow_rotation: bool,
    /// "volume" | "area" | "longest_side" | "weight" | "slack"
    pub sort_key: String,
    /// Run greedy with all 5 sort orderings and keep best result.
    #[serde(default = "default_true")]
    pub multi_start: bool,
}

fn default_true() -> bool { true }

impl Default for GreedyConfig {
    fn default() -> Self {
        Self { allow_rotation: true, sort_key: "volume".to_string(), multi_start: true }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Simulated Annealing
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaConfig {
    pub initial_temperature: f64,
    pub final_temperature:   f64,
    pub cooling_rate:        f64,
    pub iterations_per_temp: usize,
    pub max_iterations:      usize,
    /// Random position attempts per Relocate / PlaceUnplaced move.
    #[serde(default = "default_attempts")]
    pub position_attempts:   usize,
}

fn default_attempts() -> usize { 64 }

impl Default for SaConfig {
    fn default() -> Self {
        Self {
            initial_temperature: 10_000.0,
            final_temperature:   0.1,
            cooling_rate:        0.995,
            iterations_per_temp: 300,
            max_iterations:      1_000_000,
            position_attempts:   64,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Genetic Algorithm
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GaConfig {
    pub enabled:          bool,
    pub population_size:  usize,
    pub generations:      usize,
    pub tournament_size:  usize,
    pub crossover_rate:   f64,
    pub mutation_rate:    f64,
    pub elitism_fraction: f64,
    pub parallel:         bool,
}

impl Default for GaConfig {
    fn default() -> Self {
        Self {
            enabled: false, population_size: 60, generations: 600,
            tournament_size: 3, crossover_rate: 0.85,
            mutation_rate: 0.05, elitism_fraction: 0.10, parallel: true,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Objective weights
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectiveWeights {
    pub makespan:          f64,
    pub utilisation:       f64,
    pub tardiness:         f64,
    pub violation_penalty: f64,
}

impl Default for ObjectiveWeights {
    fn default() -> Self {
        Self { makespan: 0.40, utilisation: 0.35, tardiness: 0.20, violation_penalty: 0.05 }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Root config
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub yard:             YardConfig,
    pub greedy:           GreedyConfig,
    pub sa:               SaConfig,
    pub ga:               GaConfig,
    pub objective:        ObjectiveWeights,
    pub seed:             u64,
    pub time_budget_secs: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            yard:             YardConfig::default(),
            greedy:           GreedyConfig::default(),
            sa:               SaConfig::default(),
            ga:               GaConfig::default(),
            objective:        ObjectiveWeights::default(),
            seed:             42,
            time_budget_secs: 300.0,
        }
    }
}
