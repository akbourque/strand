// src/rope/insert.rs
use super::*;

impl BTreeRope {
    pub fn replace_range(&mut self, start: usize, end: usize, text: &str) {
        debug_assert!(start <= end, "Fatal: Invalid replace range");
        if start < end {
            self.delete(start, end);
        }
        if !text.is_empty() {
            self.insert(start, text);
        }
    }

    pub fn insert(&mut self, index: usize, text: &str) {
        if text.is_empty() { return; }
        self.is_dirty = true;

        let (path, local_idx) = self.route_with_path(index);
        let leaf_id = *path.last().unwrap();

        let mut full_text = String::new();
        {
            let leaf = self.arena.get(leaf_id);
            for &tb in leaf.text_blocks.iter() {
                if let Some(t) = self.allocator.read_text(tb) {
                    full_text.push_str(t);
                }
            }
        }

        full_text.insert_str(local_idx, text);

        let leaf_mut = self.arena.get_mut(leaf_id);
        leaf_mut.lengths.truncate(0);
        leaf_mut.line_counts.truncate(0);
        leaf_mut.text_blocks.truncate(0);

        let new_text_id = self.allocator.alloc(full_text.len() as u32);
        self.allocator.write_text(new_text_id, &full_text);

        let total_full_lines = full_text.bytes().filter(|&b| b == b'\n').count();
        leaf_mut.text_blocks.push(new_text_id);
        leaf_mut.lengths.push(full_text.len());
        leaf_mut.line_counts.push(total_full_lines);

        self.recalculate_metadata(self.root);
        self.split_leaf_if_needed(path);
    }

    pub(super) fn split_leaf_if_needed(&mut self, path: Vec<NodeId>) {
        let leaf_id = *path.last().unwrap();
        let leaf = self.arena.get(leaf_id);
        
        let total_len: usize = leaf.lengths.iter().sum();
        let needs_split = leaf.lengths.len() > crate::MAX_CHILDREN || (leaf.lengths.len() == 1 && total_len > 1024);
        if !needs_split { return; }

        // 1. Cut the leaf in half
        let (new_sibling_id, promoted_len, promoted_lines) = self.split_leaf_node(leaf_id);

        // 2. Climb the tree to balance it
        self.propagate_split(&path, new_sibling_id, promoted_len, promoted_lines);

        // 3. Heal the tracking arrays globally
        self.recalculate_metadata(self.root);
    }
}
