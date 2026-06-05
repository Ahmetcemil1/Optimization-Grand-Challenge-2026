use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::model::{Block, Solution};

// ── Input format ──────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct InputFile {
    pub config:    Option<Config>,
    pub blocks:    Vec<BlockRecord>,
}

#[derive(Debug, Deserialize)]
pub struct BlockRecord {
    pub id:              String,
    pub width:           u32,
    pub depth:           u32,
    #[serde(default = "one")]
    pub height:          u32,
    pub weight:          f64,
    pub earliest_start:  u32,
    pub due_date:        u32,
    pub assembly_time:   u32,
    #[serde(default = "one")]
    pub priority:        u32,
    #[serde(default)]
    pub crane_zone:      Option<u32>,
}

fn one() -> u32 { 1 }

impl From<BlockRecord> for Block {
    fn from(r: BlockRecord) -> Self {
        Block {
            id:             r.id,
            width:          r.width,
            depth:          r.depth,
            height:         r.height,
            weight:         r.weight,
            earliest_start: r.earliest_start,
            due_date:       r.due_date,
            assembly_time:  r.assembly_time,
            priority:       r.priority,
            crane_zone:     r.crane_zone,
        }
    }
}

pub fn load_input(path: &Path) -> anyhow::Result<(Vec<Block>, Option<Config>)> {
    let raw  = fs::read_to_string(path)?;
    let inp: InputFile = serde_json::from_str(&raw)?;
    let blocks: Vec<Block> = inp.blocks.into_iter().map(Block::from).collect();
    Ok((blocks, inp.config))
}

// ── Output format ─────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct OutputFile<'a> {
    pub score:        f64,
    pub placed_count: usize,
    pub total_blocks: usize,
    pub makespan:     u32,
    pub placements:   Vec<PlacementRecord<'a>>,
    pub unplaced:     Vec<&'a str>,
}

#[derive(Debug, Serialize)]
pub struct PlacementRecord<'a> {
    pub block_id:   &'a str,
    pub x:          u32,
    pub y:          u32,
    pub z:          u32,
    pub start_time: u32,
    pub rotated:    bool,
}

pub fn write_output(
    path:   &Path,
    sol:    &Solution,
    blocks: &[Block],
) -> anyhow::Result<()> {
    let mut placements_rec = Vec::new();
    let mut unplaced       = Vec::new();

    for (idx, p) in sol.placements.iter().enumerate() {
        match p {
            Some(pl) => placements_rec.push(PlacementRecord {
                block_id:   &blocks[idx].id,
                x:          pl.x,
                y:          pl.y,
                z:          pl.z,
                start_time: pl.start_time,
                rotated:    pl.rotated,
            }),
            None => unplaced.push(blocks[idx].id.as_str()),
        }
    }

    let out = OutputFile {
        score:        sol.score,
        placed_count: sol.placed_count,
        total_blocks: blocks.len(),
        makespan:     sol.makespan,
        placements:   placements_rec,
        unplaced,
    };

    let json = serde_json::to_string_pretty(&out)?;
    fs::write(path, json)?;
    Ok(())
}

// ── Default config I/O ────────────────────────────────────────────────────────

pub fn write_default_config(path: &Path) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(&Config::default())?;
    fs::write(path, json)?;
    Ok(())
}

pub fn load_config(path: &Path) -> anyhow::Result<Config> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}
