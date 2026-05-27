// src/rope/mod.rs
pub mod insert;
pub mod delete;
pub mod utils;
pub mod search;

use std::fs;
use std::path::Path;
use std::io;
use crate::{Arena, BTreeNode, NodeId, BumpAllocator};

pub struct BTreeRope {
    pub arena: Arena,
    pub allocator: BumpAllocator,
    pub root: NodeId,
    pub is_dirty: bool,
}

impl BTreeRope {
    pub fn new() -> Self {
        let mut arena = Arena::new();
        let allocator = BumpAllocator::new();
        let root = arena.alloc(BTreeNode::new_leaf());
        Self { arena, allocator, root, is_dirty: false }
    }

    pub fn from_file<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut rope = Self::new();
        rope.insert(0, &text);
        rope.is_dirty = false;
        Ok(rope)
    }

    pub fn save_to_file<P: AsRef<Path>>(&mut self, path: P) -> io::Result<()> {
        let text = self.to_string();
        fs::write(path, text)?;
        self.is_dirty = false;
        Ok(())
    }

    pub fn total_lines(&self) -> usize {
        let root = self.arena.get(self.root);
        root.line_counts.iter().sum()
    }

    pub fn len_bytes(&self) -> usize {
        let root = self.arena.get(self.root);
        root.lengths.iter().sum()
    }

    pub fn to_string(&self) -> String {
        let mut result = String::new();
        self.collect_text(self.root, &mut result);
        result
    }
}

impl Default for BTreeRope {
    fn default() -> Self {
        Self::new()
    }
}
