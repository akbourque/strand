// src/arena.rs
use crate::node::BTreeNode;
use crate::types::NodeId;

pub struct Arena {
    nodes: Vec<BTreeNode>,
}

impl Arena {
    pub fn new() -> Self {
        Self {
            // Pre-allocate to prevent early heap resizing
            nodes: Vec::with_capacity(1024), 
        }
    }

    /// Pushes a new node into contiguous memory and returns its 32-bit pointer
    pub fn alloc(&mut self, node: BTreeNode) -> NodeId {
        let index = self.nodes.len();
        
        // Ensure our 32-bit boundary is never breached.
        assert!(index < u32::MAX as usize, "Fatal: Node arena capacity exceeded.");
        
        self.nodes.push(node);
        NodeId(index as u32)
    }

    /// Fetches a node for reading (O(1) cache-friendly lookup)
    pub fn get(&self, id: NodeId) -> &BTreeNode {
        &self.nodes[id.0 as usize]
    }

    /// Fetches a node for mutation (e.g., during a node split)
    pub fn get_mut(&mut self, id: NodeId) -> &mut BTreeNode {
        &mut self.nodes[id.0 as usize]
    }
}

impl Default for Arena {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::BTreeNode;

    #[test]
    fn test_arena_allocation_sequence() {
        let mut arena = Arena::new();
        
        let node1 = BTreeNode::new_leaf();
        let id1 = arena.alloc(node1);
        assert_eq!(id1.0, 0, "Fatal: First allocation must start at index 0");

        let node2 = BTreeNode::new_internal();
        let id2 = arena.alloc(node2);
        assert_eq!(id2.0, 1, "Fatal: Second allocation must be index 1");
    }

    #[test]
    fn test_arena_node_mutation() {
        let mut arena = Arena::new();
        let id = arena.alloc(BTreeNode::new_leaf());

        // Fetch the node mutably to simulate updating a prefix sum
        let node_mut = arena.get_mut(id);
        node_mut.lengths.push(15);
        assert_eq!(node_mut.is_leaf, true, "Node identity corrupted during mutable fetch");

        // Fetch it immutably to verify the data persisted in the contiguous array
        let node_ref = arena.get(id);
        assert_eq!(node_ref.lengths.len(), 1, "Node failed to persist length array mutation");
        assert_eq!(node_ref.lengths[0], 15, "Node prefix sum corrupted");
    }
}

