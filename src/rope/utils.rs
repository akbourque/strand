// src/rope/utils.rs
use super::*;

impl BTreeRope {
    pub fn line_len(&self, row: usize) -> usize {
        let start_idx = self.line_to_index(row);
        let next_line_start = self.line_to_index(row + 1);
        next_line_start.saturating_sub(start_idx).saturating_sub(1)
    }

    pub fn read_line_range(&self, start_line: usize, end_line: usize) -> String {
        let start_idx = self.line_to_index(start_line);
        let end_idx = self.line_to_index(end_line);

        if start_idx >= end_idx { return String::new(); }

        let leaves = self.leaves_in_range(start_idx, end_idx);
        let mut result = String::new();

        for &(leaf_id, leaf_offset) in &leaves {
            let leaf = self.arena.get(leaf_id);
            let leaf_len: usize = leaf.lengths.iter().sum();
            
            let local_start = start_idx.saturating_sub(leaf_offset);
            let local_end = if end_idx < leaf_offset + leaf_len { end_idx - leaf_offset } else { leaf_len };
            if local_start >= local_end { continue; }

            let mut full_leaf_text = String::new();
            for &tb in leaf.text_blocks.iter() {
                if let Some(text) = self.allocator.read_text(tb) {
                    full_leaf_text.push_str(text);
                }
            }
            
            if local_start < full_leaf_text.len() && local_end <= full_leaf_text.len() {
                result.push_str(&full_leaf_text[local_start..local_end]);
            }
        }
        result
    }

    pub fn line_to_index(&self, mut target_line: usize) -> usize {
        let mut current_id = self.root;
        let mut byte_offset = 0;

        loop {
            let node = self.arena.get(current_id);
            if node.is_leaf {
                for &tb in node.text_blocks.iter() {
                    if let Some(text) = self.allocator.read_text(tb) {
                        for (i, b) in text.bytes().enumerate() {
                            if target_line == 0 { return byte_offset + i; }
                            if b == b'\n' { target_line -= 1; }
                        }
                        byte_offset += text.len();
                    }
                }
                return byte_offset;
            }

            let mut found = false;
            for i in 0..node.lengths.len() {
                let child_lines = node.line_counts[i];
                if target_line < child_lines {
                    current_id = node.children[i];
                    found = true;
                    break;
                } else {
                    target_line -= child_lines;
                    byte_offset += node.lengths[i];
                }
            }

            if !found { return byte_offset; }
        }
    }

    pub fn index_to_line(&self, mut target_index: usize) -> usize {
        let mut current_id = self.root;
        let mut line_offset = 0;

        loop {
            let node = self.arena.get(current_id);
            if node.is_leaf {
                let mut local_idx = target_index;
                for &tb in node.text_blocks.iter() {
                    if let Some(text) = self.allocator.read_text(tb) {
                        if local_idx < text.len() {
                            line_offset += text[..local_idx].bytes().filter(|&b| b == b'\n').count();
                            return line_offset;
                        } else {
                            line_offset += text.bytes().filter(|&b| b == b'\n').count();
                            local_idx -= text.len();
                        }
                    }
                }
                return line_offset;
            }

            let mut found = false;
            for i in 0..node.lengths.len() {
                let child_len = node.lengths[i];
                if target_index < child_len {
                    current_id = node.children[i];
                    found = true;
                    break;
                } else {
                    target_index -= child_len;
                    line_offset += node.line_counts[i];
                }
            }

            if !found { return line_offset; }
        }
    }

    // --- Internal Routing Helpers ---

    pub(super) fn route_with_path(&self, mut target_index: usize) -> (Vec<NodeId>, usize) {
        let mut path = Vec::with_capacity(8);
        let mut current_id = self.root;

        loop {
            path.push(current_id);
            let node = self.arena.get(current_id);

            if node.is_leaf { return (path, target_index); }

            let mut found = false;
            for (i, &child_len) in node.lengths.iter().enumerate() {
                if target_index < child_len {
                    current_id = node.children[i];
                    found = true;
                    break;
                } else {
                    target_index -= child_len;
                }
            }

            if !found {
                let last_idx = node.children.len().saturating_sub(1);
                current_id = node.children[last_idx];
            }
        }
    }

    pub(super) fn leaves_in_range(&self, start: usize, end: usize) -> Vec<(NodeId, usize)> {
        let mut leaves = Vec::new();
        self.collect_leaves(self.root, 0, start, end, &mut leaves);
        leaves
    }

    pub(super) fn collect_leaves(&self, node_id: NodeId, mut current_offset: usize, start: usize, end: usize, leaves: &mut Vec<(NodeId, usize)>) {
        let node = self.arena.get(node_id);
        if node.is_leaf {
            leaves.push((node_id, current_offset));
            return;
        }

        for (i, &child_len) in node.lengths.iter().enumerate() {
            let child_end = current_offset + child_len;
            if current_offset < end && child_end > start {
                self.collect_leaves(node.children[i], current_offset, start, end, leaves);
            }
            current_offset += child_len;
            if current_offset >= end { break; }
        }
    }

    pub(super) fn collect_text(&self, node_id: NodeId, result: &mut String) {
        let node = self.arena.get(node_id);
        if node.is_leaf {
            for &tb in node.text_blocks.iter() {
                if let Some(text) = self.allocator.read_text(tb) {
                    result.push_str(text);
                }
            }
        } else {
            for &child in node.children.iter() {
                self.collect_text(child, result);
            }
        }
    }

    pub(super) fn recalculate_metadata(&mut self, node_id: NodeId) -> (usize, usize) {
        let node = self.arena.get(node_id);
        if node.is_leaf {
            let total_len = node.lengths.iter().sum();
            let total_lines = node.line_counts.iter().sum();
            return (total_len, total_lines);
        }

        let children: Vec<NodeId> = node.children.iter().copied().collect();
        let mut total_len = 0;
        let mut total_lines = 0;

        for (i, &child_id) in children.iter().enumerate() {
            let (child_len, child_lines) = self.recalculate_metadata(child_id);
            let node_mut = self.arena.get_mut(node_id);
            node_mut.lengths[i] = child_len;
            node_mut.line_counts[i] = child_lines;
            total_len += child_len;
            total_lines += child_lines;
        }

        (total_len, total_lines)
    }
}
