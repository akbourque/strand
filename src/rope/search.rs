// src/rope/search.rs
use super::*;

impl BTreeRope {
    /// Finds the absolute byte index of the first occurrence of `query` 
    /// starting at or after `start_byte`.
    pub fn search_forward(&self, query: &str, start_byte: usize) -> Option<usize> {
        if query.is_empty() { return None; }
        
        let total_len = self.len_bytes();
        if start_byte >= total_len { return None; }

        // Send the scout to grab every leaf from our cursor to the end of the file
        let leaves = self.leaves_in_range(start_byte, total_len);
        let query_len = query.len();
        
        let mut overlap_buffer = String::new();
        let mut overlap_start_idx = 0;

        for &(leaf_id, leaf_offset) in &leaves {
            let leaf = self.arena.get(leaf_id);
            
            // Extract the leaf text (Standard memory extraction)
            let mut leaf_text = String::new();
            for &tb in leaf.text_blocks.iter() {
                if let Some(t) = self.allocator.read_text(tb) {
                    leaf_text.push_str(t);
                }
            }

            if leaf_text.is_empty() { continue; }

            // --- 1. Check the Cross-Boundary Overlap ---
            if !overlap_buffer.is_empty() {
                let needed = query_len.saturating_sub(1);
                
                // Safely find a valid UTF-8 boundary to slice on
                let mut take_len = needed.min(leaf_text.len());
                while take_len > 0 && !leaf_text.is_char_boundary(take_len) {
                    take_len -= 1;
                }
                
                overlap_buffer.push_str(&leaf_text[..take_len]);
                
                if let Some(match_idx) = overlap_buffer.find(query) {
                    return Some(overlap_start_idx + match_idx);
                }
            }

            // --- 2. Calculate Local Bounds ---
            let local_start = if start_byte > leaf_offset {
                start_byte - leaf_offset
            } else {
                0
            };

            // --- 3. Search the Pure Leaf Interior ---
            if local_start < leaf_text.len() {
                let searchable_text = &leaf_text[local_start..];
                if let Some(match_idx) = searchable_text.find(query) {
                    return Some(leaf_offset + local_start + match_idx);
                }
            }

            // --- 4. Prep the Overlap Buffer for the Next Leaf ---
            // We grab the last (query_len - 1) bytes of this leaf.
            let mut overlap_size = (query_len - 1).min(leaf_text.len());
            
            // Guarantee we don't slice a UTF-8 character in half
            let mut start_slice = leaf_text.len() - overlap_size;
            while start_slice < leaf_text.len() && !leaf_text.is_char_boundary(start_slice) {
                start_slice += 1;
                overlap_size -= 1;
            }

            if overlap_size > 0 {
                overlap_buffer.clear();
                overlap_buffer.push_str(&leaf_text[start_slice..]);
                overlap_start_idx = leaf_offset + start_slice;
            }
        }

        None
    }

    /// Finds the absolute byte index of the last occurrence of `query` 
    /// strictly before `start_byte`.
    pub fn search_backward(&self, query: &str, start_byte: usize) -> Option<usize> {
        if query.is_empty() || start_byte == 0 { return None; }

        let leaves = self.leaves_in_range(0, start_byte);
        let query_len = query.len();
        
        let mut overlap_buffer = String::new();

        // Iterate strictly in reverse
        for &(leaf_id, leaf_offset) in leaves.iter().rev() {
            let leaf = self.arena.get(leaf_id);
            
            let mut leaf_text = String::new();
            for &tb in leaf.text_blocks.iter() {
                if let Some(t) = self.allocator.read_text(tb) {
                    leaf_text.push_str(t);
                }
            }

            if leaf_text.is_empty() { continue; }

            // Calculate the local boundary for this leaf
            let leaf_len = leaf_text.len();
            let local_end = if start_byte < leaf_offset + leaf_len {
                start_byte - leaf_offset
            } else {
                leaf_len
            };

            let searchable_text = &leaf_text[..local_end];

            // --- 1. Check the Cross-Boundary Overlap ---
            if !overlap_buffer.is_empty() {
                let needed = query_len.saturating_sub(1);
                
                // Safely find a valid UTF-8 boundary from the END of the leaf text
                let mut take_start = searchable_text.len().saturating_sub(needed);
                while take_start < searchable_text.len() && !searchable_text.is_char_boundary(take_start) {
                    take_start += 1;
                }
                
                let mut combined = String::new();
                combined.push_str(&searchable_text[take_start..]);
                combined.push_str(&overlap_buffer);
                
                if let Some(match_idx) = combined.rfind(query) {
                    return Some(leaf_offset + take_start + match_idx);
                }
            }

            // --- 2. Search the Pure Leaf Interior ---
            if let Some(match_idx) = searchable_text.rfind(query) {
                return Some(leaf_offset + match_idx);
            }

            // --- 3. Prep the Overlap Buffer for the Previous Leaf ---
            // We grab the FIRST (query_len - 1) bytes of this leaf.
            let mut overlap_size = (query_len - 1).min(searchable_text.len());
            while overlap_size > 0 && !searchable_text.is_char_boundary(overlap_size) {
                overlap_size -= 1;
            }

            if overlap_size > 0 {
                overlap_buffer.clear();
                overlap_buffer.push_str(&searchable_text[..overlap_size]);
            }
        }

        None
    }
}

