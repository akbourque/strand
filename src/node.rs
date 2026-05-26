// src/node.rs
use crate::{NodeId, TextId, ArrayVec};

pub const MAX_CHILDREN: usize = 16; 
const CAPACITY: usize = MAX_CHILDREN + 1; // The Overflow Slot

#[derive(Debug, Clone)]
pub struct BTreeNode {
    /// Inline array of prefix sums
    pub lengths: ArrayVec<usize, CAPACITY>,

    /// Tracks newlines per branch
    pub line_counts: ArrayVec<usize, CAPACITY>, 

    /// Inline array of pointers to other Arena nodes
    pub children: ArrayVec<NodeId, CAPACITY>, 
    
    /// Inline array of pointers to the TextPool
    pub text_blocks: ArrayVec<TextId, CAPACITY>,  

    /// Is this node a leaf?
    pub is_leaf: bool,
}

impl BTreeNode {
    pub fn new_leaf() -> Self {
        Self {
            lengths: ArrayVec::default(),
            line_counts: ArrayVec::default(),
            children: ArrayVec::default(),
            text_blocks: ArrayVec::default(),
            is_leaf: true,
        }
    }

    pub fn new_internal() -> Self {
        Self {
            lengths: ArrayVec::default(),
            line_counts: ArrayVec::default(),
            children: ArrayVec::default(),
            text_blocks: ArrayVec::default(),
            is_leaf: false,
        }
    }
}
