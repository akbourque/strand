// src/bump_allocator.rs
use crate::TextId;

#[derive(Default)]
pub struct BumpAllocator {
    end: u32,
    buf: Vec<u8>, 
}

impl BumpAllocator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            end: 0,
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn clear(&mut self) {
        self.end = 0;
        self.buf.clear();
    }

    // --- Core Memory API ---

    pub fn alloc(&mut self, size: u32) -> TextId {
        let total_size = size + 8; // 8 bytes for overhead (capacity + length)
        let offset = self.end;
        
        let new_end = self.end + total_size;
        
        // Dynamically grow the backing vector if needed
        if new_end as usize > self.buf.len() {
            let new_cap = (self.buf.len() * 2).max(new_end as usize).max(1024);
            self.buf.resize(new_cap, 0);
        }
        
        self.end = new_end;
        
        // Write the capacity to the first 4 bytes of the header
        let idx = offset as usize;
        self.buf[idx..idx + 4].copy_from_slice(&size.to_ne_bytes());
        
        // Initialize the actual text length to 0 in the next 4 bytes
        self.buf[idx + 4..idx + 8].copy_from_slice(&0u32.to_ne_bytes());
        
        TextId(offset)
    }

    // --- The Data Plane API ---

    /// Writes a standard Rust string into the allocated block
    pub fn write_text(&mut self, id: TextId, text: &str) {
        let bytes = text.as_bytes();
        let len = bytes.len() as u32;
        let idx = id.0 as usize;
        
        // Read the capacity from the header to enforce bounds
        let mut cap_bytes = [0u8; 4];
        cap_bytes.copy_from_slice(&self.buf[idx..idx + 4]);
        let cap = u32::from_ne_bytes(cap_bytes);
        
        assert!(len <= cap, "Text exceeds block capacity!");
        
        // Write the actual text length into the header
        self.buf[idx + 4..idx + 8].copy_from_slice(&len.to_ne_bytes());
        
        // Slam the UTF-8 bytes right after the 8-byte header
        let start_idx = idx + 8;
        self.buf[start_idx..start_idx + bytes.len()].copy_from_slice(bytes);
    }

    /// Safely reads the text out of the block as a Rust string slice
    pub fn read_text(&self, id: TextId) -> Option<&str> {
        let idx = id.0 as usize;
        
        // Read the text length from the header
        let mut len_bytes = [0u8; 4];
        len_bytes.copy_from_slice(&self.buf[idx + 4..idx + 8]);
        let len = u32::from_ne_bytes(len_bytes) as usize;
        
        if len == 0 { return Some(""); }
        
        let start_idx = idx + 8;
        let bytes = &self.buf[start_idx..start_idx + len];
        std::str::from_utf8(bytes).ok()
    }
}
