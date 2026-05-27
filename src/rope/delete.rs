// src/rope/delete.rs
use super::*;

impl BTreeRope {
    pub fn delete(&mut self, start: usize, end: usize) {
        if start >= end { return; }
        self.is_dirty = true;
        
        let leaves = self.leaves_in_range(start, end);
        if leaves.is_empty() { return; }

        for &(leaf_id, leaf_offset) in &leaves {
            let leaf = self.arena.get(leaf_id);
            let leaf_len: usize = leaf.lengths.iter().sum();
            let leaf_end = leaf_offset + leaf_len;

            let local_start = start.saturating_sub(leaf_offset);
            let local_end = if end < leaf_end { end - leaf_offset } else { leaf_len };

            self.delete_local(leaf_id, local_start, local_end);
        }

        self.recalculate_metadata(self.root);
    }

    pub(super) fn delete_local(&mut self, leaf_id: NodeId, local_start: usize, local_end: usize) {
        let leaf = self.arena.get_mut(leaf_id);
        debug_assert!(leaf.is_leaf, "Fatal: delete_local called on an internal node");
        debug_assert!(local_start <= local_end, "Fatal: Invalid local delete range");

        let mut full_text = String::new();
        for &tb in leaf.text_blocks.iter() {
            if let Some(text) = self.allocator.read_text(tb) {
                full_text.push_str(text);
            }
        }

        full_text.replace_range(local_start..local_end, "");

        leaf.lengths.truncate(0);
        leaf.line_counts.truncate(0);
        leaf.text_blocks.truncate(0);

        if !full_text.is_empty() {
            let text_len = full_text.len();
            let text_lines = full_text.bytes().filter(|&b| b == b'\n').count();

            let new_text_id = self.allocator.alloc(text_len as u32);
            self.allocator.write_text(new_text_id, &full_text);

            leaf.text_blocks.push(new_text_id);
            leaf.lengths.push(text_len);
            leaf.line_counts.push(text_lines);
        }
    }

    /// Slices a dense leaf perfectly in half and allocates a new right sibling.
    /// Returns: (New Sibling NodeId, Promoted Length, Promoted Line Count)
    pub(super) fn split_leaf_node(&mut self, leaf_id: NodeId) -> (NodeId, usize, usize) {
        let mut full_text = String::new();
        {
            let leaf = self.arena.get(leaf_id);
            for &tb in leaf.text_blocks.iter() {
                if let Some(t) = self.allocator.read_text(tb) {
                    full_text.push_str(t);
                }
            }
        }

        let mid = full_text.len() / 2;
        let left_str = &full_text[..mid];
        let right_str = &full_text[mid..];

        // 1. Rewrite the Left Sibling (mutate in-place)
        let left_id = self.allocator.alloc(left_str.len() as u32);
        self.allocator.write_text(left_id, left_str);
        let left_lines = left_str.bytes().filter(|&b| b == b'\n').count();

        let leaf_mut = self.arena.get_mut(leaf_id);
        leaf_mut.lengths.truncate(0);
        leaf_mut.line_counts.truncate(0);
        leaf_mut.text_blocks.truncate(0);
        leaf_mut.text_blocks.push(left_id);
        leaf_mut.lengths.push(left_str.len());
        leaf_mut.line_counts.push(left_lines);

        // 2. Construct the Brand New Right Sibling leaf
        let right_id = self.allocator.alloc(right_str.len() as u32);
        self.allocator.write_text(right_id, right_str);
        let right_lines = right_str.bytes().filter(|&b| b == b'\n').count();

        let mut sibling = BTreeNode::new_leaf();
        sibling.text_blocks.push(right_id);
        sibling.lengths.push(right_str.len());
        sibling.line_counts.push(right_lines);

        let sibling_id = self.arena.alloc(sibling);
        
        (sibling_id, right_str.len(), right_lines)
    }

    /// Pushes a newly split sibling upward through the internal nodes, 
    /// splitting them if they exceed MAX_CHILDREN, and potentially creating a new root.
    pub(super) fn propagate_split(
        &mut self, 
        path: &[NodeId], 
        mut new_child_id: NodeId, 
        mut promoted_len: usize, 
        mut promoted_lines: usize
    ) {
        let mut child_to_promote = Some(new_child_id);

        for &node_id in path.iter().rev().skip(1) {
            let node = self.arena.get_mut(node_id);
            if let Some(child_id) = child_to_promote.take() {
                node.children.push(child_id);
                node.lengths.push(promoted_len);
                node.line_counts.push(promoted_lines);
            }

            // Check if this internal node now overshoots MAX_CHILDREN
            if node.lengths.len() > crate::MAX_CHILDREN {
                let split_idx = node.lengths.len() / 2;
                let mut internal_sibling = BTreeNode::new_internal();

                for &l in &node.lengths[split_idx..] { internal_sibling.lengths.push(l); }
                for &lc in &node.line_counts[split_idx..] { internal_sibling.line_counts.push(lc); }
                for &c in &node.children[split_idx..] { internal_sibling.children.push(c); }

                node.lengths.truncate(split_idx);
                node.line_counts.truncate(split_idx);
                node.children.truncate(split_idx);

                promoted_len = internal_sibling.lengths.iter().sum();
                promoted_lines = internal_sibling.line_counts.iter().sum();
                child_to_promote = Some(self.arena.alloc(internal_sibling));
            } else {
                break; // Balanced!
            }
        }

        // 4. Create a fresh new root if the old root split apart
        if let Some(final_child_id) = child_to_promote {
            let mut new_root = BTreeNode::new_internal();
            let old_root_id = self.root;
            let old_root = self.arena.get(old_root_id);

            let old_root_len: usize = old_root.lengths.iter().sum();
            let old_root_lines: usize = old_root.line_counts.iter().sum();

            new_root.children.push(old_root_id);
            new_root.lengths.push(old_root_len);
            new_root.line_counts.push(old_root_lines);

            new_root.children.push(final_child_id);
            new_root.lengths.push(promoted_len);
            new_root.line_counts.push(promoted_lines);

            self.root = self.arena.alloc(new_root);
        }
    }
}
