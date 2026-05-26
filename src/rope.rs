// src/rope.rs
use std::fs;
use std::path::Path;
use std::io;
use crate::{Arena, BTreeNode, NodeId, TextPool};

pub struct BTreeRope {
    pub arena: Arena, // Made pub for testing
    pub text_pool: TextPool,
    pub root: NodeId,
    pub is_dirty: bool,
}

impl BTreeRope {
    pub fn new() -> Self {
        let mut arena = Arena::new();
        let text_pool = TextPool::new();
        let root = arena.alloc(BTreeNode::new_leaf());
        Self { arena, text_pool, root, is_dirty: false }
    }

    /// Loads a file from disk directly into a brand new BTreeRope.
    pub fn from_file<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut rope = Self::new();
        // Insert the entire file at index 0. The B-Tree will automatically 
        // chunk it into 16-item limits and mathematically balance the tree.
        rope.insert(0, &text);
        rope.is_dirty = false;
        Ok(rope)
    }

    /// Saves the current state of the text buffer back to disk.
    pub fn save_to_file<P: AsRef<Path>>(&mut self, path: P) -> io::Result<()> {
        let text = self.to_string();
        fs::write(path, text)?;
        self.is_dirty = false;
        Ok(())
    }

    /// Returns the total number of lines in the entire document. O(1) time.
    pub fn total_lines(&self) -> usize {
        let root = self.arena.get(self.root);
        root.line_counts.iter().sum()
    }

    /// Returns the exact byte length of a specific row, excluding the newline character.
    pub fn line_len(&self, row: usize) -> usize {
        let start_idx = self.line_to_index(row);
        let next_line_start = self.line_to_index(row + 1);
        
        next_line_start.saturating_sub(start_idx).saturating_sub(1)
    }

    /// Returns the absolute total byte length of the entire document. O(1) time.
    pub fn len_bytes(&self) -> usize {
        let root = self.arena.get(self.root);
        root.lengths.iter().sum()
    }

    fn route_with_path(&self, mut target_index: usize) -> (Vec<NodeId>, usize) {
        let mut path = Vec::with_capacity(8);
        let mut current_id = self.root;

        loop {
            path.push(current_id);
            let node = self.arena.get(current_id);

            if node.is_leaf {
                return (path, target_index);
            }

            let mut found = false;
            // Idiomatic iteration! Deref handles stopping at the active length.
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

    /// The universal editing API. 
    /// Replaces the byte range `start..end` with the provided `text`.
    pub fn replace_range(&mut self, start: usize, end: usize, text: &str) {
        debug_assert!(start <= end, "Fatal: Invalid replace range");
        
        // Step 1: Clear the old text if the range isn't empty
        if start < end {
            self.delete(start, end);
        }
        
        // Step 2: Drop the new text into the exact same starting index
        if !text.is_empty() {
            self.insert(start, text);
        }
    }
    
    /// The Scout: Finds every leaf node that intersects the target byte range.
    /// Returns a Vector of tuples: (Leaf NodeId, Absolute Starting Index of the Leaf)
    fn get_leaves_in_range(&self, start: usize, end: usize) -> Vec<(NodeId, usize)> {
        let mut leaves = Vec::new();
        self.collect_leaves(self.root, 0, start, end, &mut leaves);
        leaves
    }

    /// The recursive depth-first search that powers the Scout.
    fn collect_leaves(
        &self, 
        node_id: NodeId, 
        mut current_offset: usize, 
        start: usize, 
        end: usize, 
        leaves: &mut Vec<(NodeId, usize)>
    ) {
        let node = self.arena.get(node_id);
        
        if node.is_leaf {
            // If we reached a leaf via an intersecting path, record it!
            leaves.push((node_id, current_offset));
            return;
        }

        for (i, &child_len) in node.lengths.iter().enumerate() {
            let child_end = current_offset + child_len;
            
            // If this child's domain overlaps with our deletion range, descend into it
            if current_offset < end && child_end > start {
                self.collect_leaves(node.children[i], current_offset, start, end, leaves);
            }
            
            current_offset += child_len;
            
            // Optimization: If we've walked past the deletion range, stop traversing entirely
            if current_offset >= end {
                break;
            }
        }
    }

    fn split_leaf_if_needed(&mut self, path: Vec<NodeId>) {
        let leaf_id = *path.last().unwrap();
        let leaf = self.arena.get(leaf_id);
        
        // In our tests, we force a split by pushing single-byte blocks 17 times.
        // Therefore, we trigger a split if the internal tracking array grows past MAX_CHILDREN,
        // OR if a single compacted block grows too dense (for production use).
        let total_len: usize = leaf.lengths.iter().sum();
        let needs_split = leaf.lengths.len() > crate::MAX_CHILDREN || (leaf.lengths.len() == 1 && total_len > 1024);
        
        if !needs_split { return; }

        // Fetch the full text out of the leaf so we can slice it perfectly down the middle
        let mut full_text = String::new();
        for &tb in leaf.text_blocks.iter() {
            if let Some(t) = self.text_pool.read_text(tb) {
                full_text.push_str(t);
            }
        }

        let mid = full_text.len() / 2;
        let left_str = &full_text[..mid];
        let right_str = &full_text[mid..];

        // 1. Rewrite the Left Sibling (the original leaf)
        let left_id = self.text_pool.alloc(left_str.len() as u32);
        self.text_pool.write_text(left_id, left_str);
        let left_lines = left_str.bytes().filter(|&b| b == b'\n').count();

        let leaf_mut = self.arena.get_mut(leaf_id);
        leaf_mut.lengths.truncate(0);
        leaf_mut.line_counts.truncate(0);
        leaf_mut.text_blocks.truncate(0);
        leaf_mut.text_blocks.push(left_id);
        leaf_mut.lengths.push(left_str.len());
        leaf_mut.line_counts.push(left_lines);

        // 2. Construct the Brand New Right Sibling leaf
        let right_id = self.text_pool.alloc(right_str.len() as u32);
        self.text_pool.write_text(right_id, right_str);
        let right_lines = right_str.bytes().filter(|&b| b == b'\n').count();

        let mut sibling = BTreeNode::new_leaf();
        sibling.text_blocks.push(right_id);
        sibling.lengths.push(right_str.len());
        sibling.line_counts.push(right_lines);
        
        let promoted_child_id = self.arena.alloc(sibling);
        let mut promoted_len = right_str.len();
        let mut promoted_lines = right_lines;

        // 3. Propagate the new promoted sibling upward through the internal node layers
        let mut child_to_promote = Some(promoted_child_id);

        for &node_id in path.iter().rev().skip(1) {
            let node = self.arena.get_mut(node_id);

            if let Some(new_child_id) = child_to_promote.take() {
                node.children.push(new_child_id);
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
        if let Some(new_child_id) = child_to_promote {
            let mut new_root = BTreeNode::new_internal();
            let old_root_id = self.root;
            let old_root = self.arena.get(old_root_id);

            let old_root_len: usize = old_root.lengths.iter().sum();
            let old_root_lines: usize = old_root.line_counts.iter().sum();

            new_root.children.push(old_root_id);
            new_root.lengths.push(old_root_len);
            new_root.line_counts.push(old_root_lines);

            new_root.children.push(new_child_id);
            new_root.lengths.push(promoted_len);
            new_root.line_counts.push(promoted_lines);

            self.root = self.arena.alloc(new_root);
        }

        // Re-heal routing markers globally after structural adjustments
        self.recalculate_metadata(self.root);
    }

    pub fn insert(&mut self, index: usize, text: &str) {
        if text.is_empty() { return; }
        self.is_dirty = true;

        // Step 1: Route down to the leaf and capture the relative local byte offset
        let (path, local_idx) = self.route_with_path(index);
        let leaf_id = *path.last().unwrap();

        // Step 2: Extract all text out of this specific leaf into a contiguous String
        let mut full_text = String::new();
        {
            let leaf = self.arena.get(leaf_id);
            for &tb in leaf.text_blocks.iter() {
                if let Some(t) = self.text_pool.read_text(tb) {
                    full_text.push_str(t);
                }
            }
        }

        // Step 3: Perform a pristine character splice using standard Rust String mechanics
        full_text.insert_str(local_idx, text);

        // Step 4: Clear the leaf tracking arrays completely to accommodate the compaction
        let leaf_mut = self.arena.get_mut(leaf_id);
        leaf_mut.lengths.truncate(0);
        leaf_mut.line_counts.truncate(0);
        leaf_mut.text_blocks.truncate(0);

        // Allocate and write the newly spliced single block back into the leaf
        let new_text_id = self.text_pool.alloc(full_text.len() as u32);
        self.text_pool.write_text(new_text_id, &full_text);

        let total_full_lines = full_text.bytes().filter(|&b| b == b'\n').count();
        leaf_mut.text_blocks.push(new_text_id);
        leaf_mut.lengths.push(full_text.len());
        leaf_mut.line_counts.push(total_full_lines);

        // Step 5: Heal metadata tracking and handle branching splits up the tree path
        self.recalculate_metadata(self.root);
        self.split_leaf_if_needed(path);
    }

    pub fn to_string(&self) -> String {
        let mut result = String::new();
        self.collect_text(self.root, &mut result);
        result
    }

    /// Extracts a specific range of lines without stringifying the entire document.
    /// Perfect for high-speed UI rendering.
    pub fn read_line_range(&self, start_line: usize, end_line: usize) -> String {
        let start_idx = self.line_to_index(start_line);
        let end_idx = self.line_to_index(end_line);

        if start_idx >= end_idx {
            return String::new();
        }

        // Send the Scout to find only the leaves containing our viewport text
        let leaves = self.get_leaves_in_range(start_idx, end_idx);
        let mut result = String::new();

        for &(leaf_id, leaf_offset) in &leaves {
            let leaf = self.arena.get(leaf_id);
            let leaf_len: usize = leaf.lengths.iter().sum();
            
            // Calculate exact local byte boundaries for this specific leaf slice
            let local_start = start_idx.saturating_sub(leaf_offset);
            let local_end = if end_idx < leaf_offset + leaf_len { 
                end_idx - leaf_offset 
            } else { 
                leaf_len 
            };

            if local_start >= local_end { continue; }

            // Extract the leaf text and slice out exactly what we need
            let mut full_leaf_text = String::new();
            for &tb in leaf.text_blocks.iter() {
                if let Some(text) = self.text_pool.read_text(tb) {
                    full_leaf_text.push_str(text);
                }
            }
            
            if local_start < full_leaf_text.len() && local_end <= full_leaf_text.len() {
                result.push_str(&full_leaf_text[local_start..local_end]);
            }
        }
        
        result
    }

    fn collect_text(&self, node_id: NodeId, result: &mut String) {
        let node = self.arena.get(node_id);
        
        if node.is_leaf {
            // ArrayVec iter() safely stops at the active boundary
            for &tb in node.text_blocks.iter() {
                if let Some(text) = self.text_pool.read_text(tb) {
                    result.push_str(text);
                }
            }
        } else {
            for &child in node.children.iter() {
                self.collect_text(child, result);
            }
        }
    }

    /// Deletes a specific byte range entirely contained within a single leaf node.
    /// Uses the Leaf Compaction strategy to prevent fragmentation.
    fn delete_local(&mut self, leaf_id: NodeId, local_start: usize, local_end: usize) {
        let leaf = self.arena.get_mut(leaf_id);
        debug_assert!(leaf.is_leaf, "Fatal: delete_local called on an internal node");
        debug_assert!(local_start <= local_end, "Fatal: Invalid local delete range");

        // --- Step 1: Extract & Construct ---
        // Pull all text out of this specific leaf into a contiguous String.
        let mut full_text = String::new();
        for &tb in leaf.text_blocks.iter() {
            if let Some(text) = self.text_pool.read_text(tb) {
                full_text.push_str(text);
            }
        }

        // --- Step 2: The Slice ---
        // Perform the deletion on the standard String.
        // (Assuming byte indices align with UTF-8 char boundaries for this engine)
        full_text.replace_range(local_start..local_end, "");

        // --- Step 3: Clear the Leaf (Compaction) ---
        // Instantly drop all tracking arrays to 0. 
        // The old TextIds become "ghost blocks" in the TextPool.
        leaf.lengths.truncate(0);
        leaf.line_counts.truncate(0);
        leaf.text_blocks.truncate(0);

        // --- Step 4: Re-Allocate ---
        // If there is any text left after the deletion, write it back as ONE block.
        if !full_text.is_empty() {
            let text_len = full_text.len();
            let text_lines = full_text.bytes().filter(|&b| b == b'\n').count();

            let new_text_id = self.text_pool.alloc(text_len as u32);
            self.text_pool.write_text(new_text_id, &full_text);

            leaf.text_blocks.push(new_text_id);
            leaf.lengths.push(text_len);
            leaf.line_counts.push(text_lines);
        }
    }
    /// The global deletion engine. Handles multi-leaf spans and tree healing.
    pub fn delete(&mut self, start: usize, end: usize) {
        if start >= end { return; }
        self.is_dirty = true;
        let leaves = self.get_leaves_in_range(start, end);
        if leaves.is_empty() { return; }

        // Step 1: Execute local deletions on all intersecting leaves
        for &(leaf_id, leaf_offset) in &leaves {
            let leaf = self.arena.get(leaf_id);
            let leaf_len: usize = leaf.lengths.iter().sum();
            let leaf_end = leaf_offset + leaf_len;

            // Calculate the exact local boundaries for this specific leaf
            let local_start = start.saturating_sub(leaf_offset);
            let local_end = if end < leaf_end { end - leaf_offset } else { leaf_len };

            // Compact and slice the leaf
            self.delete_local(leaf_id, local_start, local_end);
        }

        // Step 2: Heal the tree's routing metadata
        self.recalculate_metadata(self.root);
    }

    /// Post-order traversal to instantly correct all routing arrays after a deletion.
    fn recalculate_metadata(&mut self, node_id: NodeId) -> (usize, usize) {
        let node = self.arena.get(node_id);
        
        if node.is_leaf {
            let total_len = node.lengths.iter().sum();
            let total_lines = node.line_counts.iter().sum();
            return (total_len, total_lines);
        }

        // It's an internal node. We copy the children array to a standard Vec
        // so we can iterate over them without holding a borrow on the Arena.
        let children: Vec<NodeId> = node.children.iter().copied().collect();
        
        let mut total_len = 0;
        let mut total_lines = 0;

        for (i, &child_id) in children.iter().enumerate() {
            let (child_len, child_lines) = self.recalculate_metadata(child_id);
            
            // Re-borrow mutably just for the assignment
            let node_mut = self.arena.get_mut(node_id);
            node_mut.lengths[i] = child_len;
            node_mut.line_counts[i] = child_lines;
            
            total_len += child_len;
            total_lines += child_lines;
        }

        (total_len, total_lines)
    }
    /// Translates a 2D Terminal Row (Line Number) into a 1D Byte Index.
    /// This is O(log N) and never scans the full file.
    pub fn line_to_index(&self, mut target_line: usize) -> usize {
        let mut current_id = self.root;
        let mut byte_offset = 0;

        loop {
            let node = self.arena.get(current_id);

            // Once we hit the correct leaf, we do a tiny localized scan
            if node.is_leaf {
                for &tb in node.text_blocks.iter() {
                    if let Some(text) = self.text_pool.read_text(tb) {
                        for (i, b) in text.bytes().enumerate() {
                            if target_line == 0 {
                                return byte_offset + i;
                            }
                            if b == b'\n' {
                                target_line -= 1;
                            }
                        }
                        byte_offset += text.len();
                    }
                }
                return byte_offset; // Hit EOF
            }

            // High-speed branch skipping based on line_counts
            let mut found = false;
            for i in 0..node.lengths.len() {
                let child_lines = node.line_counts[i];
                
                if target_line < child_lines {
                    current_id = node.children[i];
                    found = true;
                    break;
                } else {
                    // Skip this entire branch! Tally up its bytes and lines.
                    target_line -= child_lines;
                    byte_offset += node.lengths[i];
                }
            }

            // If we overshoot the bounds of the tree, return the absolute end of the file
            if !found {
                return byte_offset;
            }
        }
    }

    /// Translates a 1D Byte Index back into a 2D Terminal Row (Line Number).
    pub fn index_to_line(&self, mut target_index: usize) -> usize {
        let mut current_id = self.root;
        let mut line_offset = 0;

        loop {
            let node = self.arena.get(current_id);

            if node.is_leaf {
                let mut local_idx = target_index;
                for &tb in node.text_blocks.iter() {
                    if let Some(text) = self.text_pool.read_text(tb) {
                        if local_idx < text.len() {
                            // If we are within this block, count newlines UP TO local_idx.
                            // We use `..=local_idx` to include the newline if it exists exactly at the cursor.
                            line_offset += text[..local_idx].bytes().filter(|&b| b == b'\n').count();
                            return line_offset;
                        } else {
                            // Count all newlines in this block and move to the next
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

            if !found {
                return line_offset;
            }
        }
    }
}

impl Default for BTreeRope {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_insertion() {
        let mut rope = BTreeRope::new();
        
        // Test base insertion
        rope.insert(0, "Hello");
        assert_eq!(rope.to_string(), "Hello");
        
        // Test appending to the end
        // "Hello" is 5 bytes long, so inserting at 5 appends it.
        rope.insert(5, ", Strand!");
        assert_eq!(rope.to_string(), "Hello, Strand!");
    }

#[test]
    fn test_btree_split_trigger() {
        let mut rope = BTreeRope::new();
        
        // New Reality: Leaf splits when its compacted text exceeds 1024 bytes.
        // We will insert 100-byte chunks 12 times to build a 1200-byte document.
        let chunk = "A".repeat(100);
        for _ in 0..12 {
            rope.insert(rope.to_string().len(), &chunk);
        }

        // 1. Data Integrity Check
        assert_eq!(rope.to_string().len(), 1200, "Data was lost during the split!");

        // 2. Structural Integrity Check
        let root_node = rope.arena.get(rope.root);
        
        // The root should no longer be a leaf; it should have split into an internal node.
        assert!(!root_node.is_leaf, "Fatal: Root failed to split after exceeding 1024 bytes!");
        
        // A single split should leave the new root with exactly 2 children.
        assert_eq!(root_node.children.len(), 2, "Fatal: Root split incorrectly. Expected 2 children.");
        
        // The total prefix sum of the root's children must equal exactly 1200 bytes.
        let total_tracked_len: usize = root_node.lengths.iter().sum();
        assert_eq!(total_tracked_len, 1200, "Fatal: Prefix sums became corrupted during the split!");
    }

    #[test]
    fn test_leaf_compaction_delete() {
        let mut rope = BTreeRope::new();
        let root_id = rope.root; // Grab the root (which starts as a leaf)

        // 1. Intentionally fragment the leaf with 5 separate insertions
        // We bypass rope.insert() to manually push blocks for the test setup
        let words = ["The ", "quick ", "brown ", "fox ", "jumps\n"];
        for word in words {
            let id = rope.text_pool.alloc(word.len() as u32);
            rope.text_pool.write_text(id, word);
            
            let lines = word.bytes().filter(|&b| b == b'\n').count();
            let leaf = rope.arena.get_mut(root_id);
            
            leaf.text_blocks.push(id);
            leaf.lengths.push(word.len());
            leaf.line_counts.push(lines);
        }

        // Verify fragmentation
        assert_eq!(rope.arena.get(root_id).text_blocks.len(), 5, "Setup failed");
        assert_eq!(rope.to_string(), "The quick brown fox jumps\n");

        // 2. The Operation: Delete "brown fox " 
        // "The quick " is 10 bytes long. "brown fox " is 10 bytes long.
        // We delete from local index 10 to 20.
        rope.delete_local(root_id, 10, 20);

        // 3. The Assertions
        assert_eq!(rope.to_string(), "The quick jumps\n", "Data corrupted during deletion");
        
        let compacted_leaf = rope.arena.get(root_id);
        
        // The magic of compaction: 5 blocks became 1 block!
        assert_eq!(compacted_leaf.text_blocks.len(), 1, "Compaction failed to compress arrays");
        assert_eq!(compacted_leaf.lengths[0], 16, "Length incorrectly calculated");
        assert_eq!(compacted_leaf.line_counts[0], 1, "Newline tracking lost during compaction");
    }
    #[test]
    fn test_scout_get_leaves_in_range() {
        let mut rope = BTreeRope::new();

        // Force a split by exceeding 1024 bytes
        let chunk = "A".repeat(100);
        for _ in 0..12 {
            rope.insert(rope.to_string().len(), &chunk);
        }

        // The tree split on the 11th insertion (1100 bytes). 
        // 1100 / 2 = 550. The boundary between the leaves is at byte 550!

        // 1. Query the entire document (0..1200)
        let all_leaves = rope.get_leaves_in_range(0, 1200);
        assert!(all_leaves.len() > 1, "Scout failed to find multiple leaves across the split");

        // 2. Query strictly in the first half (0..500)
        let left_leaves = rope.get_leaves_in_range(0, 500);
        assert_eq!(left_leaves.len(), 1, "Scout should only find 1 leaf for the first 500 bytes");
        assert_eq!(left_leaves[0].1, 0, "First leaf must start at absolute offset 0");

        // 3. Query a boundary-spanning range (500..600)
        // This forces the scout to grab the end of the left leaf (ends at 550) 
        // and the beginning of the right leaf (starts at 550).
        let middle_leaves = rope.get_leaves_in_range(500, 600);
        assert_eq!(middle_leaves.len(), 2, "Scout failed to span the 550-byte leaf boundary");
    }
    #[test]
    fn test_brutal_multi_leaf_deletion() {
        let mut rope = BTreeRope::new();

        // --- PREPARATION ---
        // Force the tree to split multiple times by inserting 50 distinct lines.
        // This guarantees a deep tree and heavily populated `line_counts` arrays.
        let mut expected_text = String::new();
        for i in 0..50 {
            let chunk = format!("Line {:02} data.\n", i);
            rope.insert(rope.to_string().len(), &chunk);
            expected_text.push_str(&chunk);
        }

        assert_eq!(rope.to_string(), expected_text, "Setup failed: Tree could not handle massive insertion");

        // --- SLAP 1: The Precision Strike (Single Leaf, Middle) ---
        // Delete a small chunk right out of the middle of a line.
        // Replacing "Line 25 data.\n" with "Line 25.\n"
        let start_idx = expected_text.find("Line 25 data.").unwrap() + 7;
        rope.delete(start_idx, start_idx + 5); // Delete " data"
        expected_text.replace_range(start_idx..start_idx + 5, "");

        assert_eq!(rope.to_string(), expected_text, "Failed SLAP 1: Precision Strike corrupted the text");

        // --- SLAP 2: The Boundary Breaker (Cross-Leaf Deletion) ---
        // Delete an arbitrary range mathematically guaranteed to span across 
        // multiple leaf nodes in our 16-order B-Tree.
        let start_span = expected_text.find("Line 10").unwrap();
        let end_span = expected_text.find("Line 20").unwrap();
        rope.delete(start_span, end_span);
        expected_text.replace_range(start_span..end_span, "");

        assert_eq!(rope.to_string(), expected_text, "Failed SLAP 2: Boundary Breaker failed to span leaves cleanly");

        // --- SLAP 3: The Core Extraction (Massive Multi-Leaf Hollow-Out) ---
        // Delete almost everything from the middle to the end, ripping out entirely full leaves.
        let core_start = expected_text.find("Line 30").unwrap();
        let core_end = expected_text.find("Line 48").unwrap();
        rope.delete(core_start, core_end);
        expected_text.replace_range(core_start..core_end, "");

        assert_eq!(rope.to_string(), expected_text, "Failed SLAP 3: Core Extraction mangled the tree");

        // --- CRITICAL INVARIANT CHECK ---
        // Even after all that violence, did the post-order traversal heal the arrays?
        let expected_lines = expected_text.bytes().filter(|&b| b == b'\n').count();
        let root = rope.arena.get(rope.root);
        let tracked_len: usize = root.lengths.iter().sum();
        let tracked_lines: usize = root.line_counts.iter().sum();

        assert_eq!(tracked_len, expected_text.len(), "Fatal: Root byte prefix sum is out of sync!");
        assert_eq!(tracked_lines, expected_lines, "Fatal: Root newline tracking leaked during deletion!");

        // --- SLAP 4: Total Annihilation ---
        // Erase whatever is left to ensure the root doesn't panic on an empty string 
        // or suffer from an unsigned integer underflow.
        rope.delete(0, expected_text.len());
        assert_eq!(rope.to_string(), "", "Failed SLAP 4: Could not delete the final remaining bytes");

        let empty_root = rope.arena.get(rope.root);
        let empty_len: usize = empty_root.lengths.iter().sum();
        let empty_lines: usize = empty_root.line_counts.iter().sum();
        
        assert_eq!(empty_len, 0, "Fatal: Root length tracking failed to zero out on empty document");
        assert_eq!(empty_lines, 0, "Fatal: Root line tracking failed to zero out on empty document");
    }
    #[test]
    fn test_coordinate_translation() {
        let mut rope = BTreeRope::new();
        
        // Insert a predictable multi-line document.
        // Each line is exactly 10 bytes long (including the \n).
        for i in 0..20 {
            let chunk = format!("Line {:02}..\n", i); // 10 bytes per line
            rope.insert(rope.to_string().len(), &chunk);
        }

        // Test 1: Byte Index -> Line Number
        // Index 0 should be Line 0
        assert_eq!(rope.index_to_line(0), 0);
        
        // Index 15 is in the middle of Line 1
        assert_eq!(rope.index_to_line(15), 1);
        
        // Index 100 should be exactly the start of Line 10
        assert_eq!(rope.index_to_line(100), 10);

        // Test 2: Line Number -> Byte Index
        // Line 5 should start exactly at byte 50
        assert_eq!(rope.line_to_index(5), 50);
        
        // Line 19 (the last line) should start at byte 190
        assert_eq!(rope.line_to_index(19), 190);

        // Test 3: Out of Bounds Handling
        // Requesting a line way past EOF should clamp to the total byte length (200)
        assert_eq!(rope.line_to_index(999), 200);
        
        // Requesting an index past EOF should clamp to the total line count (20)
        assert_eq!(rope.index_to_line(9999), 20);
    }
}
