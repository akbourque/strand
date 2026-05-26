// src/editor.rs
use crate::keymap::{KeyCombo, KeyMap};
use crate::{BTreeRope, Command, Mode};
use crossterm::event::{KeyCode, KeyModifiers};
use std::collections::HashMap;
use std::mem::discriminant;

// Define a clean type alias for our command handlers.
// Each handler takes a mutable reference to the editor state and the specific command payload.
type CommandHandler = Box<dyn Fn(&mut Editor, Command)>;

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
    pub cursor_row: usize,
    pub cursor_col: usize,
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
    pub message: String,   // For errors or status updates
    pub should_quit: bool, //  The clean exit flag
    pub filepath: Option<String>,

    // --- Visual Mode & Registers ---
    pub visual_anchor: Option<usize>,
    pub unnamed_register: String,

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
            message: String::new(),
            should_quit: false,
            keymap: KeyMap::new(),
            filepath: None,
            visual_anchor: None,
            unnamed_register: String::new(),
        };
        editor.initialize_registry();
        editor
    }

    /// The new grand central station for keyboard input.
    pub fn process_keypress(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        let combo = KeyCombo { code, modifiers };
        let mut cmd_to_execute = None;

        // 1. Intercept hard-coded mode escapes
        if code == KeyCode::Esc {
            if self.mode == Mode::Insert {
                self.execute(Command::CommitInsertBuffer);
            }
            self.execute(Command::SwitchMode(Mode::Normal));
            return;
        }

        if self.mode == Mode::Insert && code == KeyCode::Delete {
            self.execute(Command::CommitInsertBuffer);
            self.execute(Command::DeleteForward);
            return;
        }

        // ---  Flush the uncommitted text before navigating! ---
        if self.mode == Mode::Insert
            && matches!(
                code,
                KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Home
                    | KeyCode::End
            )
        {
            self.execute(Command::CommitInsertBuffer);
            // Notice we DO NOT return here! We want it to fall through
            // so the router can still process the movement command below.
        }

        // 2. Route through the active KeyMap
        match self.mode {
            Mode::Normal => {
                cmd_to_execute = self.keymap.normal.get(&combo).cloned();
            }
            Mode::Insert => {
                if let Some(cmd) = self.keymap.insert.get(&combo).cloned() {
                    cmd_to_execute = Some(cmd);
                } else if modifiers.is_empty() || modifiers == KeyModifiers::SHIFT {
                    // Fallback for standard typing
                    if let KeyCode::Char(c) = code {
                        cmd_to_execute = Some(Command::BufferChar(c));
                    }
                }
            }
            Mode::Command => {
                if let Some(cmd) = self.keymap.command.get(&combo).cloned() {
                    cmd_to_execute = Some(cmd);
                } else if modifiers.is_empty() || modifiers == KeyModifiers::SHIFT {
                    // Fallback for typing into the command bar
                    if let KeyCode::Char(c) = code {
                        cmd_to_execute = Some(Command::AppendCommand(c));
                    }
                }
            }
            Mode::Visual => {
                cmd_to_execute = self.keymap.visual.get(&combo).cloned();
            }
        }

        // 3. Fire the payload into the registry
        if let Some(cmd) = cmd_to_execute {
            self.execute(cmd);
        }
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

    /// This serves as our clean configuration table.
    /// To add a new command to Strand, you just add one line here.
    fn initialize_registry(&mut self) {
        // --- 1. Text Insertion ---
        self.register_command(Command::InsertText(String::new()), |ed, cmd| {
            if let Command::InsertText(text) = cmd {
                let start_idx = ed.current_byte_index();
                let action = ed.apply_edit(start_idx, start_idx, &text);
                ed.undo_stack.push(action);
                ed.redo_stack.clear();
            }
        });

        // --- 2. Deletions ---
        self.register_command(Command::DeleteBackwards, |ed, _| {
            let current_idx = ed.current_byte_index();
            if current_idx > 0 {
                let start_idx = current_idx - 1;
                let action = ed.apply_edit(start_idx, current_idx, "");
                ed.undo_stack.push(action);
                ed.redo_stack.clear();
            }
        });

        self.register_command(Command::DeleteForward, |ed, _| {
            let start_idx = ed.current_byte_index();
            let max_bytes = ed.buffer.len_bytes();

            // Only perform the deletion if there is actually a byte ahead of us to delete!
            if start_idx < max_bytes {
                let action = ed.apply_edit(start_idx, start_idx + 1, "");
                ed.undo_stack.push(action);
                ed.redo_stack.clear();
            }
        });

        self.register_command(Command::DeleteRange { start: 0, end: 0 }, |ed, cmd| {
            if let Command::DeleteRange { start, end } = cmd {
                let action = ed.apply_edit(start, end, "");
                ed.undo_stack.push(action);
                ed.redo_stack.clear();
            }
        });

        // --- 3. Time Travel (Undo/Redo) ---
        self.register_command(Command::Undo, |ed, _| {
            if let Some(action) = ed.undo_stack.pop() {
                ed.buffer.replace_range(
                    action.start,
                    action.start + action.new_text.len(),
                    &action.old_text,
                );
                ed.cursor_row = action.old_cursor.0;
                ed.cursor_col = action.old_cursor.1;
                ed.redo_stack.push(action);
            }
        });

        self.register_command(Command::Redo, |ed, _| {
            if let Some(action) = ed.redo_stack.pop() {
                ed.buffer.replace_range(
                    action.start,
                    action.start + action.old_text.len(),
                    &action.new_text,
                );
                ed.cursor_row = action.new_cursor.0;
                ed.cursor_col = action.new_cursor.1;
                ed.undo_stack.push(action);
            }
        });

        // --- 4. Navigation Moves (Bounds Checked!) ---
        self.register_command(Command::MoveUp, |ed, _| {
            ed.cursor_row = ed.cursor_row.saturating_sub(1);
            ed.snap_cursor_to_line_end();
        });

        self.register_command(Command::MoveDown, |ed, _| {
            let total_lines = ed.buffer.total_lines();
            if ed.cursor_row < total_lines {
                ed.cursor_row += 1;
            }
            ed.snap_cursor_to_line_end();
        });

        self.register_command(Command::MoveLeft, |ed, _| {
            if ed.cursor_col > 0 {
                ed.cursor_col -= 1;
            } else if ed.cursor_row > 0 {
                // Wrap around to the end of the previous line!
                ed.cursor_row -= 1;
                ed.cursor_col = ed.buffer.line_len(ed.cursor_row);
            }
        });

        self.register_command(Command::MoveRight, |ed, _| {
            let line_len = ed.buffer.line_len(ed.cursor_row);
            if ed.cursor_col < line_len {
                ed.cursor_col += 1;
            } else if ed.cursor_row < ed.buffer.total_lines() {
                // Wrap around to the start of the next line!
                ed.cursor_row += 1;
                ed.cursor_col = 0;
            }
        });

        self.register_command(Command::MoveToLineStart, |ed, _| {
            ed.cursor_col = 0;
        });

        self.register_command(Command::MoveToLineEnd, |ed, _| {
            let current_line_start = ed.buffer.line_to_index(ed.cursor_row);
            let next_line_start = ed.buffer.line_to_index(ed.cursor_row + 1);
            ed.cursor_col = next_line_start
                .saturating_sub(current_line_start)
                .saturating_sub(1);
        });

        // --- 5. Modal State Management
        self.register_command(Command::SwitchMode(Mode::Normal), |ed, cmd| {
            if let Command::SwitchMode(m) = cmd {
                ed.mode = m;
                ed.command_buffer.clear();
                ed.message.clear(); // Clear old messages when moving around
                //
                if ed.mode == Mode::Visual {
                    ed.visual_anchor = Some(ed.current_byte_index());
                } else {
                    ed.visual_anchor = None;
                }
            }
        });

        self.register_command(Command::AppendCommand(' '), |ed, cmd| {
            if let Command::AppendCommand(c) = cmd {
                ed.command_buffer.push(c);
            }
        });

        self.register_command(Command::BackspaceCommand, |ed, _| {
            ed.command_buffer.pop();
            // If they backspace the colon, drop them back to Normal mode
            if ed.command_buffer.is_empty() {
                ed.mode = Mode::Normal;
            }
        });

        self.register_command(Command::ExecuteCommand, Editor::handle_execute_command);

        // --- 6. Modal Insert Buffering ---
        self.register_command(Command::BufferChar(' '), |ed, cmd| {
            if let Command::BufferChar(c) = cmd {
                ed.insert_buffer.push(c);
            }
        });

        self.register_command(Command::BufferBackspace, |ed, _| {
            // If there is text in our staging area, just pop it off.
            if !ed.insert_buffer.is_empty() {
                ed.insert_buffer.pop();
            } else {
                // If the staging area is empty, they are backspacing into
                // the already-committed text. We can fire a normal delete!
                let current_idx = ed.current_byte_index();
                if current_idx > 0 {
                    let start_idx = current_idx - 1;
                    let action = ed.apply_edit(start_idx, current_idx, "");
                    ed.undo_stack.push(action);
                    ed.redo_stack.clear();
                }
            }
        });

        self.register_command(Command::CommitInsertBuffer, |ed, _| {
            if !ed.insert_buffer.is_empty() {
                // --- THE RUST MAGIC ---
                // Take ownership of the string data, leaving an empty String in ed.insert_buffer.
                // The borrow on `ed` is completely released immediately after this line!
                let text_to_insert = std::mem::take(&mut ed.insert_buffer);

                let start_idx = ed.current_byte_index();
                let action = ed.apply_edit(start_idx, start_idx, &text_to_insert);

                ed.undo_stack.push(action);
                ed.redo_stack.clear();

                // Note: We don't even need to call ed.insert_buffer.clear() anymore
                // because std::mem::take already left it empty!
            }
        });

        // --- 7. Registers & Clipboard ---
        self.register_command(Command::Yank, Editor::handle_yank);
        self.register_command(Command::Paste, Editor::handle_paste);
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
        // Vertical Scrolling
        if self.cursor_row < self.row_offset {
            self.row_offset = self.cursor_row; // Push camera up
        }
        if self.cursor_row >= self.row_offset + self.screen_rows {
            self.row_offset = self.cursor_row - self.screen_rows + 1; // Push camera down
        }

        // Horizontal Scrolling
        if self.cursor_col < self.col_offset {
            self.col_offset = self.cursor_col; // Push camera left
        }
        if self.cursor_col >= self.col_offset + self.screen_cols {
            self.col_offset = self.cursor_col - self.screen_cols + 1; // Push camera right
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
    fn register_command<F>(&mut self, sample: Command, handler: F)
    where
        F: Fn(&mut Editor, Command) + 'static,
    {
        self.registry
            .insert(discriminant(&sample), Box::new(handler));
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

    // --- Command Handlers ---

    /// Handles the parsing and execution of the modal command bar (e.g., :w, :q)
    fn handle_execute_command(ed: &mut Editor, _cmd: Command) {
        let raw_cmd = ed.command_buffer.trim().to_string();
        ed.command_buffer.clear();
        ed.mode = Mode::Normal;

        let parts: Vec<&str> = raw_cmd.split_whitespace().collect();
        if parts.is_empty() {
            return;
        }

        match parts[0] {
            "w" | "write" => {
                let target_path = if parts.len() > 1 {
                    Some(parts[1].to_string())
                } else {
                    ed.filepath.clone()
                };

                if let Some(path) = target_path {
                    match ed.buffer.save_to_file(&path) {
                        Ok(_) => {
                            ed.filepath = Some(path.clone());
                            ed.message = format!("\"{}\" written", path);
                        }
                        Err(e) => ed.message = format!("E212: Can't open file for writing: {}", e),
                    }
                } else {
                    ed.message = "E32: No file name".to_string();
                }
            }
            "q" | "quit" => {
                if ed.buffer.is_dirty {
                    ed.message = "E37: No write since last change (add ! to override)".to_string();
                } else {
                    ed.should_quit = true;
                }
            }
            "q!" => {
                ed.should_quit = true;
            }
            "e" | "edit" | "e!" => {
                let is_override = parts[0] == "e!";

                if parts.len() < 2 {
                    ed.message = "E32: No file name".to_string();
                    return;
                }

                if ed.buffer.is_dirty && !is_override {
                    ed.message = "E37: No write since last change (add ! to override)".to_string();
                    return;
                }

                let filepath = parts[1];
                match crate::rope::BTreeRope::from_file(filepath) {
                    Ok(new_buffer) => {
                        ed.buffer = new_buffer;
                        ed.filepath = Some(filepath.to_string());
                        ed.cursor_row = 0;
                        ed.cursor_col = 0;
                        ed.row_offset = 0;
                        ed.col_offset = 0;
                        ed.undo_stack.clear();
                        ed.redo_stack.clear();
                        ed.message = format!("\"{}\" loaded", filepath);
                    }
                    // --- NEW: Handle missing files gracefully ---
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        ed.buffer = crate::rope::BTreeRope::new();
                        ed.filepath = Some(filepath.to_string());
                        ed.cursor_row = 0;
                        ed.cursor_col = 0;
                        ed.row_offset = 0;
                        ed.col_offset = 0;
                        ed.undo_stack.clear();
                        ed.redo_stack.clear();
                        ed.message = format!("\"{}\" [New File]", filepath);
                    }
                    Err(e) => ed.message = format!("Error loading file: {}", e),
                }
            }
            _ if parts[0].parse::<usize>().is_ok() => {
                let target_line = parts[0].parse::<usize>().unwrap();
                let total_lines = ed.buffer.total_lines();
                
                // 1-indexed translation, clamped to the file bounds
                let safe_line = target_line.saturating_sub(1).min(total_lines);
                
                ed.cursor_row = safe_line;
                ed.cursor_col = 0; // Snap to the start of the target line
                
                // We don't even need to touch the camera offsets; 
                // ed.scroll() runs immediately after execution and snaps the viewport!
            }
            _ => ed.message = format!("Not an editor command: {}", parts[0]),
        }
    }

    /// Extracts the text between the visual anchor and the cursor into the unnamed register
    fn handle_yank(ed: &mut Editor, _cmd: Command) {
        if ed.mode == Mode::Visual {
            if let Some(anchor) = ed.visual_anchor {
                let current = ed.current_byte_index();

                // The user could have highlighted backwards or forwards!
                let start = anchor.min(current);
                let end = anchor.max(current);

                if start < end {
                    // Note: We use to_string() here for simplicity right now.
                    // Once we build a `read_byte_range` on the B-Tree, we can swap this
                    // to avoid heap-allocating the entire file just to copy a word!
                    let full_doc = ed.buffer.to_string();
                    if end <= full_doc.len() {
                        ed.unnamed_register = full_doc[start..end].to_string();
                        ed.message = format!("{} bytes yanked", ed.unnamed_register.len());
                    }
                }
            }
        }

        // Yanking always snaps you back to normal mode
        ed.mode = Mode::Normal;
        ed.visual_anchor = None;
    }

    /// Injects the unnamed register into the B-Tree.
    /// If in Visual mode, it replaces the highlighted text!
    fn handle_paste(ed: &mut Editor, _cmd: Command) {
        if !ed.unnamed_register.is_empty() {
            // Determine our insertion/replacement boundaries
            let (start, end) = if ed.mode == Mode::Visual && ed.visual_anchor.is_some() {
                let anchor = ed.visual_anchor.unwrap();
                let current = ed.current_byte_index();
                (anchor.min(current), anchor.max(current))
            } else {
                let current = ed.current_byte_index();
                (current, current)
            };

            let text_to_insert = ed.unnamed_register.clone();

            // Slam it into the tree and record the unified action on the undo stack
            let action = ed.apply_edit(start, end, &text_to_insert);
            ed.undo_stack.push(action);
            ed.redo_stack.clear();

            ed.message = format!("Pasted {} bytes", text_to_insert.len());
        }

        // Always snap back to normal mode after pasting
        ed.mode = Mode::Normal;
        ed.visual_anchor = None;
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
