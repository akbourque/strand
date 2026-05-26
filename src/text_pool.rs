// src/text_pool.rs
use std::collections::BTreeMap;
use crate::TextId;

// --- FreeMap (Internal Memory Router) ---

#[derive(Debug, Default)]
struct FreeMap {
    // block size -> offsets of free blocks with that size
    map: BTreeMap<u32, Vec<TextId>>, 
}

impl FreeMap {
    fn new() -> Self { Self::default() }

    fn clear(&mut self) { self.map.clear(); }

    fn remove_lower_bound(&mut self, blksize: u32) -> Option<TextId> {
        let iter = self.map.range_mut(blksize..);
        for (_, vec) in iter {
            if !vec.is_empty() {
                return Some(vec.pop().unwrap());
            }
        }
        None
    }

    fn remove(&mut self, blksize: u32, id: TextId) -> bool {
        if let Some(vec) = self.map.get_mut(&blksize) {
            if let Some(pos) = vec.iter().position(|&x| x == id) {
                vec.swap_remove(pos);
                return true;
            }
        }
        false
    }

    fn insert(&mut self, blksize: u32, id: TextId) {
        let vec = self.map.entry(blksize).or_insert_with(|| Vec::with_capacity(1));
        vec.push(id);
    }
}

// --- TextPool (The Byte Storage Engine) ---

const FREE: u32 = 1;
const CHUNK_SIZE: u32 = 16;
const BLOCK_MASK: u32 = CHUNK_SIZE - 1;
pub const MAX_BLOCK_SIZE: u32 = u32::MAX;
const BLOCK_OVERHEAD: u32 = 12; // 4 (header flags) + 4 (text len) + 4 (footer flags)

#[derive(Default)]
pub struct TextPool {
    end: u32,
    map: FreeMap,
    buf: Vec<u8>, 
}

impl TextPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            end: 0,
            map: FreeMap::new(),
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn clear(&mut self) {
        self.end = 0;
        self.map.clear();
        self.buf.clear();
    }

    // --- Block Math & Flags (Upgraded to u32) ---

    fn flags(&self, id: TextId) -> u32 {
        let idx = id.0 as usize;
        let f = u32::from_ne_bytes([
            self.buf[idx], self.buf[idx + 1], 
            self.buf[idx + 2], self.buf[idx + 3]
        ]);
        assert!((f & 0xE) == 0);
        f
    }

    fn is_free(&self, id: TextId) -> bool {
        (self.flags(id) & FREE) != 0
    }

    fn size(&self, id: TextId) -> u32 {
        self.flags(id) & !0x0F
    }

    fn capacity(&self, id: TextId) -> u32 {
        self.size(id) - BLOCK_OVERHEAD
    }

    fn text_size(&self, id: TextId) -> u32 {
        let idx = id.0 as usize;
        u32::from_ne_bytes([
            self.buf[idx + 4], self.buf[idx + 5], 
            self.buf[idx + 6], self.buf[idx + 7]
        ])
    }

    fn set_header(&mut self, id: TextId, free: bool, blksz: u32) -> u32 {
        assert!(blksz > 0 && blksz % 16 == 0);
        let flags = blksz | (if free { FREE } else { 0 });
        let idx = id.0 as usize;
        let b_sz = blksz as usize;

        // Write Header & Footer
        self.buf[idx..idx + 4].copy_from_slice(&flags.to_ne_bytes());
        self.buf[idx + b_sz - 4..idx + b_sz].copy_from_slice(&flags.to_ne_bytes());
        
        // Init text size to 0
        self.buf[idx + 4..idx + 8].copy_from_slice(&0u32.to_ne_bytes());
        
        id.0 + blksz
    }

    fn set_text_len(&mut self, id: TextId, len: u32) {
        assert!(len <= self.capacity(id));
        let idx = id.0 as usize;
        self.buf[idx + 4..idx + 8].copy_from_slice(&len.to_ne_bytes());
    }

    fn ensure(&mut self, amount: u32) {
        let unallocated = (self.buf.len() as u32).saturating_sub(self.end);
        if unallocated < amount {
            let newsize = (amount - unallocated) + (self.buf.len() as u32);
            self.buf.resize(newsize as usize, 0);
        }
    }

    // --- Core Memory API ---

    pub fn alloc(&mut self, size: u32) -> TextId {
        let total_size = size + BLOCK_OVERHEAD;
        let mut blksize = total_size >> 4;
        blksize += if (total_size & 0x0F) != 0 { 1 } else { 0 };
        blksize <<= 4;

        if let Some(offset) = self.map.remove_lower_bound(blksize) {
            // Found a free block, mark it allocated
            // (TODO: Split block if it is significantly larger than needed)
            let flags = self.flags(offset) & !FREE;
            let idx = offset.0 as usize;
            let b_sz = self.size(offset) as usize;
            
            self.buf[idx..idx + 4].copy_from_slice(&flags.to_ne_bytes());
            self.buf[idx + b_sz - 4..idx + b_sz].copy_from_slice(&flags.to_ne_bytes());
            return offset;
        }

        self.ensure(blksize);
        let offset = TextId(self.end);
        self.end = self.set_header(offset, false, blksize);
        offset
    }

    // --- NEW: The Data Plane API ---

    /// Writes a standard Rust string into the allocated block
    pub fn write_text(&mut self, id: TextId, text: &str) {
        let bytes = text.as_bytes();
        let len = bytes.len() as u32;
        assert!(len <= self.capacity(id), "Text exceeds block capacity!");

        let start_idx = (id.0 + 8) as usize; // Skip flags (4) and length (4)
        self.buf[start_idx..start_idx + bytes.len()].copy_from_slice(bytes);
        self.set_text_len(id, len);
    }

    /// Safely reads the text out of the block as a Rust string slice
    pub fn read_text(&self, id: TextId) -> Option<&str> {
        let len = self.text_size(id) as usize;
        if len == 0 { return Some(""); }

        let start_idx = (id.0 + 8) as usize;
        let bytes = &self.buf[start_idx..start_idx + len];
        std::str::from_utf8(bytes).ok()
    }
}
