use serde::{Deserialize, Serialize};

// ── Block ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    pub id:             String,
    pub width:          u32,
    pub depth:          u32,
    pub height:         u32,
    pub weight:         f64,
    pub earliest_start: u32,
    pub due_date:       u32,
    pub assembly_time:  u32,
    pub priority:       u32,
    pub crane_zone:     Option<u32>,
}

impl Block {
    pub fn area(&self)         -> u32  { self.width * self.depth }
    pub fn volume(&self)       -> u32  { self.width * self.depth * self.height }
    pub fn latest_start(&self) -> u32  { self.due_date.saturating_sub(self.assembly_time) }
    pub fn slack(&self)        -> u32  { self.latest_start().saturating_sub(self.earliest_start) }
}

// ── Placement ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub block_idx:  usize,
    pub x:          u32,
    pub y:          u32,
    pub z:          u32,
    pub start_time: u32,
    pub rotated:    bool,
}

impl Placement {
    pub fn eff_width<'a>(&self, b: &'a Block)  -> u32 { if self.rotated { b.depth  } else { b.width } }
    pub fn eff_depth<'a>(&self, b: &'a Block)  -> u32 { if self.rotated { b.width  } else { b.depth } }
    pub fn finish_time(&self, b: &Block)        -> u32 { self.start_time + b.assembly_time }
}

// ── Solution ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Solution {
    pub placements:   Vec<Option<Placement>>,  // indexed by block_idx
    pub score:        f64,
    pub placed_count: usize,
    pub makespan:     u32,
}

impl Solution {
    pub fn placed(&self) -> impl Iterator<Item = &Placement> {
        self.placements.iter().filter_map(|p| p.as_ref())
    }
}

// ── Sort helpers ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
pub enum SortKey { Volume, Area, LongestSide, Weight, Slack }

impl SortKey {
    pub fn from_str(s: &str) -> Self {
        match s {
            "area"         => Self::Area,
            "longest_side" => Self::LongestSide,
            "weight"       => Self::Weight,
            "slack"        => Self::Slack,
            _              => Self::Volume,
        }
    }

    pub fn value(self, b: &Block) -> f64 {
        match self {
            Self::Volume      =>  b.volume() as f64,
            Self::Area        =>  b.area() as f64,
            Self::LongestSide =>  b.width.max(b.depth) as f64,
            Self::Weight      =>  b.weight,
            Self::Slack       => -(b.slack() as f64),  // ascending slack = tightest first
        }
    }
}

pub fn sorted_indices(blocks: &[Block], key: SortKey) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..blocks.len()).collect();
    idx.sort_unstable_by(|&a, &b| {
        key.value(&blocks[b])
            .partial_cmp(&key.value(&blocks[a]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    idx
}
