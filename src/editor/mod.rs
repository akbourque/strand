// src/editor.rs
mod ex;
mod router;
mod handlers;

use std::collections::VecDeque;
use crate::keymap::{KeyCombo, KeyMap};
use crate::{BTreeRope, Command, Mode};
use crossterm::event::{KeyCode, KeyModifiers};
use std::collections::HashMap;
use std::mem::discriminant;
use std::task::Wake;
pub use ex::*;
pub use router::*;
pub use handlers::*;

// Define a clean type alias for our command handlers.
// Each handler takes a mutable reference to the editor state and the specific command payload.
type CommandHandler = fn(&mut Editor, Command);

/// A packaged snapshot of a background document
pub struct BufferContext {
    pub id: usize,
    pub buffer: BTreeRope,
    pub filepath: Option<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub row_offset: usize,
    pub col_offset: usize,
    pub undo_stack: Vec<EditAction>,
    pub redo_stack: Vec<EditAction>,
}

pub struct EditAction {
    pub start: usize,
    pub end: usize,
    pub old_text: String,
    pub new_text: String,
    pub old_cursor: (usize, usize),
    pub new_cursor: (usize, usize),
}

pub struct Editor {
    pub buffer: BTreeRope,
    pub active_buffer_id: usize,
    pub next_buffer_id: usize,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub pending_g: bool,
    pub yank_buffer: String,

    pub undo_stack: Vec<EditAction>,
    pub redo_stack: Vec<EditAction>,

    // --- Viewport State ---
    pub row_offset: usize,
    pub col_offset: usize,
    pub screen_rows: usize,
    pub screen_cols: usize,

    pub mode: Mode,
    pub command_buffer: String,
    pub insert_buffer: String,
    pub search_buffer: String,
    pub message: String,   // For errors or status updates
    pub should_quit: bool, //  The clean exit flag
    pub filepath: Option<String>,

    // --- Visual Mode & Registers ---
    pub visual_anchor: Option<usize>,
    pub unnamed_register: String,
    pub registers: HashMap<char, String>,
    pub awaiting_register: bool,
    pub selected_register: Option<char>,

    // --- The Buffer Ring ---
    pub alternate_buffers: VecDeque<BufferContext>,

    // --- Key Maps ---
    pub keymap: KeyMap,

    // The Dispatch Table: Maps an enum variant's type to its processing logic
    registry: HashMap<std::mem::Discriminant<Command>, CommandHandler>,
}

impl Editor {
    pub fn new(screen_cols: usize, screen_rows: usize) -> Self {
        let mut editor = Self {
            buffer: BTreeRope::new(),
            cursor_row: 0,
            cursor_col: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            row_offset: 0,
            col_offset: 0,
            screen_rows,
            screen_cols,
            registry: HashMap::new(),
            mode: Mode::Normal,
            command_buffer: String::new(),
            insert_buffer: String::new(),
            search_buffer: String::new(),
            message: String::new(),
            should_quit: false,
            keymap: KeyMap::new(),
            filepath: None,
            visual_anchor: None,
            unnamed_register: String::new(),
            active_buffer_id: 1,
            next_buffer_id: 2,
            alternate_buffers: VecDeque::new(),
            pending_g: false,
            registers: HashMap::new(),
            awaiting_register: false,
            selected_register: None,
            yank_buffer: String::new(),
        };
        editor.initialize_registry();
        editor
    }

    // --- Context Switching Engine ---
    pub(super) fn stash_current_buffer(&mut self) -> BufferContext {
        BufferContext {
            id: self.active_buffer_id,
            // std::mem::take safely pulls the data out without allocating
            buffer: std::mem::take(&mut self.buffer),
            filepath: self.filepath.take(),
            cursor_row: self.cursor_row,
            cursor_col: self.cursor_col,
            row_offset: self.row_offset,
            col_offset: self.col_offset,
            undo_stack: std::mem::take(&mut self.undo_stack),
            redo_stack: std::mem::take(&mut self.redo_stack),
        }
    }

    pub(super) fn restore_buffer(&mut self, ctx: BufferContext) {
        self.active_buffer_id = ctx.id;
        self.buffer = ctx.buffer;
        self.filepath = ctx.filepath;
        self.cursor_row = ctx.cursor_row;
        self.cursor_col = ctx.cursor_col;
        self.row_offset = ctx.row_offset;
        self.col_offset = ctx.col_offset;
        self.undo_stack = ctx.undo_stack;
        self.redo_stack = ctx.redo_stack;
    }

    /// The new high-performance, flat public portal.
    /// No giant match statements—just a fast hash table lookup and dispatch!
    pub fn execute(&mut self, command: Command) {
        let key = discriminant(&command);

        // Step 1: Look up the handler and temporarily take it out
        // by borrowing it *only* for a quick closure extract.
        let has_handler = self.registry.contains_key(&key);

        if has_handler {
            // Step 2: Because we aren't holding an active reference to the map's contents,
            // we have to bypass holding the closure reference across the invocation.
            // We can fetch the handler, execute it, and keep the borrows cleanly separated.
            if let Some(handler) = self.registry.remove(&key) {
                // The map borrow is completely DEAD here. We own the handler now!
                handler(self, command);

                // Put the handler back into the registry table for the next cycle
                self.registry.insert(key, handler);
            }
        }

        self.scroll();
    }

    pub(super) fn get_current_line_indent(&self) -> String {
        let line = self.buffer.read_line_range(self.cursor_row, self.cursor_row + 1);
        line.chars()
            .take_while(|c| c.is_whitespace())
            .collect()
    }
    
    /// Prevents the cursor from floating in empty space if you move Up/Down
    /// from a long line onto a very short line.
    fn snap_cursor_to_line_end(&mut self) {
        let line_len = self.buffer.line_len(self.cursor_row);
        if self.cursor_col > line_len {
            self.cursor_col = line_len;
        }
    }

    /// The Camera Math: Adjusts the viewport offsets to guarantee the cursor is always visible.
    pub fn scroll(&mut self) {
        // The physical boundaries of the text area
        let display_rows = self.screen_rows.saturating_sub(2); // Reserve 2 row for status bar
        let gutter_width = 5;
        let display_cols = self.screen_cols.saturating_sub(gutter_width); // Reserve 5 cols for gutter

        // Vertical Scrolling
        if self.cursor_row < self.row_offset {
            self.row_offset = self.cursor_row; // Push camera up
        }
        if self.cursor_row >= self.row_offset + display_rows {
            self.row_offset = self.cursor_row.saturating_sub(display_rows) + 1; // Push camera down
        }

        // Horizontal Scrolling
        if self.cursor_col < self.col_offset {
            self.col_offset = self.cursor_col; // Push camera left
        }
        if self.cursor_col >= self.col_offset + display_cols {
            self.col_offset = self.cursor_col.saturating_sub(display_cols) + 1; // Push camera right
        }
    }

    /// Dynamically updates the viewport bounds and snaps the camera
    /// if the window shrinks past the cursor.
    pub fn resize_screen(&mut self, cols: usize, rows: usize) {
        self.screen_cols = cols;
        self.screen_rows = rows;
        self.scroll(); // Recalculate camera offsets immediately!
    }

    /// Helper function to register a sample instance of a command variant into the map.
    fn register_command(&mut self, sample: Command, handler: CommandHandler) {
        self.registry.insert(discriminant(&sample), handler);
    }

    // --- Private Structural Helpers ---
    fn apply_edit(&mut self, start: usize, end: usize, new_text: &str) -> EditAction {
        let old_cursor = (self.cursor_row, self.cursor_col);
        let mut old_text = String::new();
        if start < end {
            let full_doc = self.buffer.to_string();
            if end <= full_doc.len() {
                old_text = full_doc[start..end].to_string();
            }
        }

        self.buffer.replace_range(start, end, new_text);

        let newlines = new_text.bytes().filter(|&b| b == b'\n').count();
        if newlines > 0 {
            self.cursor_row += newlines;
            if let Some(last_line) = new_text.split('\n').last() {
                self.cursor_col = last_line.len();
            }
        } else {
            if new_text.is_empty() {
                self.set_cursor_from_byte_index(start);
            } else {
                self.cursor_col += new_text.len();
            }
        }

        EditAction {
            start,
            end,
            old_text,
            new_text: new_text.to_string(),
            old_cursor,
            new_cursor: (self.cursor_row, self.cursor_col),
        }
    }

    pub fn current_byte_index(&self) -> usize {
        let line_start_idx = self.buffer.line_to_index(self.cursor_row);
        line_start_idx + self.cursor_col
    }

    fn set_cursor_from_byte_index(&mut self, byte_idx: usize) {
        self.cursor_row = self.buffer.index_to_line(byte_idx);
        let line_start_idx = self.buffer.line_to_index(self.cursor_row);
        self.cursor_col = byte_idx.saturating_sub(line_start_idx);
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;

    #[test]
    fn test_editor_platform_interface() {
        let mut editor = Editor::new(100, 100);

        // 1. Send text input actions through the command line portal
        editor.execute(Command::InsertText("Hello\nWorld".to_string()));
        assert_eq!(editor.buffer.to_string(), "Hello\nWorld");
        assert_eq!(editor.cursor_row, 1);
        assert_eq!(editor.cursor_col, 5); // Sitting right after 'd'

        // 2. Test navigation translations through abstract commands
        editor.execute(Command::MoveToLineStart);
        assert_eq!(editor.cursor_col, 0); // Jumped back to start of line 1

        editor.execute(Command::MoveUp);
        assert_eq!(editor.cursor_row, 0); // Moved to line 0

        // 3. Test deletions on mapped state positions
        editor.execute(Command::MoveRight); // Move past 'H'
        editor.execute(Command::DeleteForward); // Erase 'e'
        assert_eq!(editor.buffer.to_string(), "Hllo\nWorld");
    }
    #[test]
    fn test_dispatch_table_undo_redo_marathon() {
        let mut editor = Editor::new(100, 100);

        // --- PHASE 1: Sequential Insertion & Undo ---
        // Type some initial code scaffolding
        editor.execute(Command::InsertText("fn main() {\n}".to_string()));
        assert_eq!(editor.buffer.to_string(), "fn main() {\n}");

        // Move cursor inside the brackets to type an expression
        // "fn main() {\n" is 12 bytes long. Line 1 column 0.
        editor.cursor_row = 1;
        editor.cursor_col = 0;
        editor.execute(Command::InsertText("    let x = 42;".to_string()));
        assert_eq!(editor.buffer.to_string(), "fn main() {\n    let x = 42;}");

        // Undo the expression insertion
        editor.execute(Command::Undo);
        assert_eq!(editor.buffer.to_string(), "fn main() {\n}");
        assert_eq!(editor.cursor_row, 1);
        assert_eq!(editor.cursor_col, 0); // Cursor snaps back to pre-edit location

        // Undo the initial setup
        editor.execute(Command::Undo);
        assert_eq!(editor.buffer.to_string(), "");
        assert_eq!(editor.cursor_row, 0);
        assert_eq!(editor.cursor_col, 0);

        // --- PHASE 2: Redo Recovery ---
        // Fast-forward back to full fulfillment
        editor.execute(Command::Redo);
        assert_eq!(editor.buffer.to_string(), "fn main() {\n}");

        editor.execute(Command::Redo);
        assert_eq!(editor.buffer.to_string(), "fn main() {\n    let x = 42;}");

        // --- PHASE 3: Interrupted Timeline (The Branching Trap) ---
        // If the user undos an action, and then types something NEW,
        // the redo stack must be cleared because they chose a new timeline.
        editor.execute(Command::Undo); // Undo the "let x = 42;" expression
        assert_eq!(editor.buffer.to_string(), "fn main() {\n}");

        // Type something entirely different instead
        editor.execute(Command::InsertText("    return;".to_string()));
        assert_eq!(editor.buffer.to_string(), "fn main() {\n    return;}");

        // Attempting to Redo the "let x = 42;" should do nothing because the stack was cleared
        editor.execute(Command::Redo);
        assert_eq!(editor.buffer.to_string(), "fn main() {\n    return;}");

        // --- PHASE 4: Forward and Backward Deletion Testing ---
        // Move cursor to line 1, column 11 (right after the 'n' in return;)
        editor.cursor_row = 1;
        editor.cursor_col = 11;

        // Backspace the semicolon
        editor.execute(Command::DeleteBackwards);
        assert_eq!(editor.buffer.to_string(), "fn main() {\n    return}");

        // Move to the start of the line and delete forward to strip the ' ' space
        editor.cursor_row = 1;
        editor.cursor_col = 0;
        editor.execute(Command::DeleteForward);
        assert_eq!(editor.buffer.to_string(), "fn main() {\n   return}");

        // Undo both mutations to make sure deletions heal flawlessly
        editor.execute(Command::Undo); // Restores the leading space
        editor.execute(Command::Undo); // Restores the semicolon
        assert_eq!(editor.buffer.to_string(), "fn main() {\n    return;}");
    }
}
