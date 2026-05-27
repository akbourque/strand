// src/lib.r
#![allow(dead_code, unused_variables, unused_mut, unused_imports)]
pub mod types;
pub mod node;
pub mod arena;
pub mod bump_allocator;
pub mod rope; 
pub mod array_vec;
pub mod command;
pub mod editor;
pub mod ui;
pub mod keymap;

pub use types::{NodeId, TextId};
pub use node::{BTreeNode, MAX_CHILDREN};
pub use arena::Arena;
pub use rope::BTreeRope;
pub use array_vec::ArrayVec;
pub use command::{Command, Mode};
pub use editor::Editor;
pub use bump_allocator::BumpAllocator;
