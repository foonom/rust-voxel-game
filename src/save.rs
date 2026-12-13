//! Versioned, atomic save file for player block edits.
//!
//! The terrain itself is procedural, so only edits need to be persisted.
//! Format (little endian):
//!   magic:   8 bytes "VXLEDIT1"
//!   version: u32
//!   seed:    u32
//!   count:   u32
//!   records: count * (x i32, y i32, z i32, block u8)

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::block::Block;
use crate::chunk::BlockPos;

const MAGIC: &[u8; 8] = b"VXLEDIT1";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 8 + 4 + 4 + 4;
const RECORD_LEN: usize = 13;
const MAX_EDITS: usize = 4_000_000;

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    Invalid(&'static str),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Io(error) => write!(f, "save I/O error: {error}"),
            SaveError::Invalid(reason) => write!(f, "invalid save file: {reason}"),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<io::Error> for SaveError {
    fn from(value: io::Error) -> Self {
        SaveError::Io(value)
    }
}

pub fn encode(seed: u32, edits: &HashMap<BlockPos, Block>) -> Vec<u8> {
    let mut records: Vec<(&BlockPos, &Block)> = edits.iter().collect();
    records.sort_by_key(|(pos, _)| (pos.x, pos.y, pos.z));

    let mut bytes = Vec::with_capacity(HEADER_LEN + records.len() * RECORD_LEN);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    bytes.extend_from_slice(&seed.to_le_bytes());
    bytes.extend_from_slice(&(records.len() as u32).to_le_bytes());
    for (pos, block) in records {
        bytes.extend_from_slice(&pos.x.to_le_bytes());
        bytes.extend_from_slice(&pos.y.to_le_bytes());
        bytes.extend_from_slice(&pos.z.to_le_bytes());
        bytes.push(*block as u8);
    }
    bytes
}

pub fn decode(bytes: &[u8]) -> Result<(u32, HashMap<BlockPos, Block>), SaveError> {
    if bytes.len() < HEADER_LEN {
        return Err(SaveError::Invalid("file is shorter than the header"));
    }
    if &bytes[..8] != MAGIC {
        return Err(SaveError::Invalid("bad magic"));
    }
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap_or_default());
    if version != VERSION {
        return Err(SaveError::Invalid("unsupported version"));
    }
    let seed = u32::from_le_bytes(bytes[12..16].try_into().unwrap_or_default());
    let count = u32::from_le_bytes(bytes[16..20].try_into().unwrap_or_default()) as usize;
    if count > MAX_EDITS {
        return Err(SaveError::Invalid("edit count is implausibly large"));
    }
    let expected = HEADER_LEN
        .checked_add(count.saturating_mul(RECORD_LEN))
        .ok_or(SaveError::Invalid("file size overflow"))?;
    if bytes.len() != expected {
        return Err(SaveError::Invalid("file length does not match edit count"));
    }

    let mut edits = HashMap::with_capacity(count);
    let mut cursor = HEADER_LEN;
    for _ in 0..count {
        let x = i32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap_or_default());
        let y = i32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap_or_default());
        let z = i32::from_le_bytes(
            bytes[cursor + 8..cursor + 12]
                .try_into()
                .unwrap_or_default(),
        );
        let block = bytes[cursor + 12];
        cursor += RECORD_LEN;
        let block = Block::from_u8(block).ok_or(SaveError::Invalid("unknown block id"))?;
        let pos = BlockPos::new(x, y, z);
        if pos.in_world() {
            edits.insert(pos, block);
        }
    }
    Ok((seed, edits))
}

/// Load edits, ignoring a save that belongs to another seed.
pub fn load(seed: u32, path: &Path) -> Result<HashMap<BlockPos, Block>, SaveError> {
    match fs::read(path) {
        Ok(bytes) => {
            let (saved_seed, edits) = decode(&bytes)?;
            if saved_seed == seed {
                Ok(edits)
            } else {
                Ok(HashMap::new())
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(error) => Err(SaveError::Io(error)),
    }
}

/// Write atomically: a temporary file is flushed, then renamed over the target.
pub fn save(seed: u32, path: &Path, edits: &HashMap<BlockPos, Block>) -> Result<(), SaveError> {
    let bytes = encode(seed, edits);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let temp = temporary_path(path);
    fs::write(&temp, &bytes)?;
    if let Ok(file) = fs::OpenOptions::new().write(true).open(&temp) {
        let _ = file.sync_all();
    }
    fs::rename(&temp, path)?;
    Ok(())
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    PathBuf::from(temp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut edits = HashMap::new();
        edits.insert(BlockPos::new(1, 2, 3), Block::Brick);
        edits.insert(BlockPos::new(-4, 70, 9), Block::Air);
        let bytes = encode(7, &edits);
        let (seed, decoded) = decode(&bytes).expect("valid save");
        assert_eq!(seed, 7);
        assert_eq!(decoded, edits);
    }

    #[test]
    fn rejects_truncated_and_bad_files() {
        assert!(decode(b"nope").is_err());
        let bytes = encode(1, &HashMap::new());
        assert!(decode(&bytes[..bytes.len() - 1]).is_err());
        let mut bad = bytes.clone();
        bad[0] = b'x';
        assert!(decode(&bad).is_err());
        let mut v2 = bytes;
        v2[8] = 9;
        assert!(decode(&v2).is_err());
    }

    #[test]
    fn file_round_trip() {
        let dir = std::env::temp_dir().join(format!("voxelcraft_save_test_{}", std::process::id()));
        let path = dir.join("world.vxl");
        let mut edits = HashMap::new();
        edits.insert(BlockPos::new(12, 34, 56), Block::Planks);
        save(99, &path, &edits).expect("save");
        let loaded = load(99, &path).expect("load");
        assert_eq!(loaded, edits);
        let other_seed = load(100, &path).expect("load other seed");
        assert!(other_seed.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
