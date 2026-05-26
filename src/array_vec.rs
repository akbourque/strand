// src/array_vec.rs
use std::ops::{Deref, DerefMut};

#[derive(Debug, Clone, Copy)]
pub struct ArrayVec<T, const N: usize> {
    data: [T; N],
    len: usize,
}

impl<T: Default + Copy, const N: usize> ArrayVec<T, N> {
    pub fn new() -> Self {
        Self {
            data: [T::default(); N],
            len: 0,
        }
    }

    /// Safely append an element
    pub fn push(&mut self, value: T) {
        debug_assert!(self.len < N, "Fatal: ArrayVec capacity exceeded");
        self.data[self.len] = value;
        self.len += 1;
    }

    /// Truncate the array instantly
    pub fn truncate(&mut self, new_len: usize) {
        debug_assert!(new_len <= self.len, "Cannot truncate to a longer length");
        self.len = new_len;
    }
}

// --- The Ergonomics Magic ---
// These implementations allow ArrayVec to act exactly like a slice &[T]

impl<T, const N: usize> Deref for ArrayVec<T, N> {
    type Target = [T];
    fn deref(&self) -> &Self::Target {
        &self.data[..self.len]
    }
}

impl<T, const N: usize> DerefMut for ArrayVec<T, N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data[..self.len]
    }
}

impl<T: Default + Copy, const N: usize> Default for ArrayVec<T, N> {
    fn default() -> Self {
        Self::new()
    }
}
