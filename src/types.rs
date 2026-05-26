// src/types.rs

/// A 32-bit index pointing into the Node Arena (The B-Tree router)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeId(pub u32);

impl Default for NodeId {
    fn default() -> Self {
        // Poison pill: instantly crashes the Arena if accidentally accessed
        Self(u32::MAX) 
    }
}

/// A 32-bit index pointing into the TextPool (The text storage)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextId(pub u32);

impl Default for TextId {
    fn default() -> Self {
        // Poison pill: instantly crashes the TextPool if accidentally accessed
        Self(u32::MAX) 
    }
}
