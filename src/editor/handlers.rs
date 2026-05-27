use super::*;

// Classifies characters for semantic word jumps
fn char_class(c: char) -> u8 {
    if c.is_whitespace() { 0 }
    else if c.is_alphanumeric() || c == '_' { 1 }
    else { 2 }
}

// Helper to grab the byte boundaries of our target text
fn get_selection_bounds(ed: &Editor) -> (usize, usize) {
    if ed.mode == Mode::Visual {
        let anchor = ed.visual_anchor.unwrap_or(ed.current_byte_index());
        let curr = ed.current_byte_index();
        if anchor < curr { (anchor, curr) } else { (curr, anchor) }
    } else {
        let idx = ed.current_byte_index();
        let text = ed.buffer.to_string();
        // Safely advance by exactly one UTF-8 character boundary
        let next_idx = text[idx..].chars().next().map(|c| idx + c.len_utf8()).unwrap_or(idx);
        (idx, next_idx)
    }
}

impl Editor {
    pub(super) fn handle_toggle_case(ed: &mut Editor, _cmd: Command) {
        let (start_byte, end_byte) = get_selection_bounds(ed);
        if start_byte == end_byte { return; }

        let full_text = ed.buffer.to_string();
        if let Some(target_str) = full_text.get(start_byte..end_byte) {
            // Flip uppercase to lowercase and vice versa
            let toggled: String = target_str.chars().map(|c| {
                if c.is_lowercase() { c.to_ascii_uppercase() }
                else if c.is_uppercase() { c.to_ascii_lowercase() }
                else { c }
            }).collect();

            let action = ed.apply_edit(start_byte, end_byte, &toggled);
            ed.undo_stack.push(action);
        }

        // Clean up state
        if ed.mode == Mode::Visual {
            ed.mode = Mode::Normal;
            ed.visual_anchor = None;
            ed.set_cursor_from_byte_index(start_byte);
        } else {
            // In Normal mode, toggle case automatically steps the cursor forward one character
            ed.cursor_col += 1; 
        }
    }

    pub(super) fn handle_shift_right(ed: &mut Editor, _cmd: Command) {
        let (start_byte, end_byte) = get_selection_bounds(ed);
        let text = ed.buffer.to_string();
        
        // Count newlines to determine which rows we are touching
        let start_line = text[..start_byte].chars().filter(|&c| c == '\n').count();
        let end_line = text[..end_byte].chars().filter(|&c| c == '\n').count();

        // THE TRICK: Iterate backwards so byte injections don't shift the indices of earlier lines!
        for row in (start_line..=end_line).rev() {
            let line_start = ed.buffer.line_to_index(row);
            let action = ed.apply_edit(line_start, line_start, "    "); // Inject 4 spaces
            ed.undo_stack.push(action);
        }

        ed.mode = Mode::Normal;
        ed.visual_anchor = None;
    }

    pub(super) fn handle_shift_left(ed: &mut Editor, _cmd: Command) {
        let (start_byte, end_byte) = get_selection_bounds(ed);
        let mut text = ed.buffer.to_string();
        
        let start_line = text[..start_byte].chars().filter(|&c| c == '\n').count();
        let end_line = text[..end_byte].chars().filter(|&c| c == '\n').count();

        // Iterate backwards
        for row in (start_line..=end_line).rev() {
            let line_start = ed.buffer.line_to_index(row);
            
            // Refresh our view of the text in case previous loop iterations changed it
            text = ed.buffer.to_string(); 
            let line_text = &text[line_start..];
            
            // Count up to 4 leading spaces
            let spaces_to_remove = line_text.chars().take(4).take_while(|c| *c == ' ').count();
            
            if spaces_to_remove > 0 {
                let action = ed.apply_edit(line_start, line_start + spaces_to_remove, "");
                ed.undo_stack.push(action);
            }
        }

        ed.mode = Mode::Normal;
        ed.visual_anchor = None;
    }

    pub(super) fn handle_open_line_below(ed: &mut Editor, _cmd: Command) {
        let line_end = ed.buffer.line_to_index(ed.cursor_row + 1);
        let indent = ed.get_current_line_indent();
        let text = format!("\n{}", indent);
        let action = ed.apply_edit(line_end, line_end, &text);
        ed.undo_stack.push(action);
        ed.mode = Mode::Insert;
    }

    pub(super) fn handle_open_line_above(ed: &mut Editor, _cmd: Command) {
        let line_start = ed.buffer.line_to_index(ed.cursor_row);
        let indent = ed.get_current_line_indent();
        let text = format!("{}\n", indent);
        let action = ed.apply_edit(line_start, line_start, &text);
        ed.undo_stack.push(action);
        ed.mode = Mode::Insert;
        ed.cursor_row = ed.cursor_row.saturating_sub(1);
        ed.cursor_col = indent.len();
    }

    pub(super) fn handle_join_lines(ed: &mut Editor, _cmd: Command) {
        if ed.cursor_row + 1 < ed.buffer.total_lines() {
            let line_end = ed.buffer.line_to_index(ed.cursor_row + 1) - 1;
            let action = ed.apply_edit(line_end, line_end + 1, " ");
            ed.undo_stack.push(action);
        }
    }

    pub(super) fn handle_smart_newline(ed: &mut Editor, _cmd: Command) {
        let idx = ed.current_byte_index();
        let indent = ed.get_current_line_indent();
        let text = format!("\n{}", indent);
        let action = ed.apply_edit(idx, idx, &text);
        ed.undo_stack.push(action);
        ed.mode = Mode::Insert;
    }
    // --- Semantic Navigation Handlers ---
    pub(super) fn handle_move_word_forward(ed: &mut Editor, _cmd: Command) {
        let full_text = ed.buffer.to_string();
        let chars: Vec<(usize, char)> = full_text.char_indices().collect();
        if chars.is_empty() { return; }

        let start_byte = ed.current_byte_index();
        let mut idx = chars.iter().position(|&(b, _)| b >= start_byte).unwrap_or(chars.len().saturating_sub(1));

        let initial_class = char_class(chars[idx].1);
        let mut transitioned = false;

        while idx < chars.len() {
            let class = char_class(chars[idx].1);
            
            // 1. Have we left the initial word?
            if !transitioned && class != initial_class {
                transitioned = true;
            }
            // 2. If we left the initial word, stop at the first non-whitespace char
            if transitioned && class != 0 {
                break;
            }
            idx += 1;
        }

        let target_byte = if idx < chars.len() { chars[idx].0 } else { full_text.len() };
        ed.set_cursor_from_byte_index(target_byte);
    }

    pub(super) fn handle_move_word_backward(ed: &mut Editor, _cmd: Command) {
        let full_text = ed.buffer.to_string();
        let chars: Vec<(usize, char)> = full_text.char_indices().collect();
        if chars.is_empty() { return; }

        let start_byte = ed.current_byte_index();
        // Start looking from the character immediately before the cursor
        let mut idx = chars.iter().position(|&(b, _)| b >= start_byte).unwrap_or(chars.len()).saturating_sub(1);

        // 1. Skip trailing whitespace
        while idx > 0 && char_class(chars[idx].1) == 0 {
            idx -= 1;
        }

        let target_class = char_class(chars[idx].1);

        // 2. Move backward until the class changes or we hit whitespace
        while idx > 0 {
            let prev_class = char_class(chars[idx - 1].1);
            if prev_class != target_class || prev_class == 0 {
                break;
            }
            idx -= 1;
        }

        let target_byte = chars[idx].0;
        ed.set_cursor_from_byte_index(target_byte);
    }

    pub(super) fn handle_move_word_end(ed: &mut Editor, _cmd: Command) {
        let full_text = ed.buffer.to_string();
        let chars: Vec<(usize, char)> = full_text.char_indices().collect();
        if chars.is_empty() { return; }

        let start_byte = ed.current_byte_index();
        let mut idx = chars.iter().position(|&(b, _)| b >= start_byte).unwrap_or(chars.len().saturating_sub(1));

        // Start looking from the character immediately after the cursor
        if idx < chars.len().saturating_sub(1) {
            idx += 1;
        }

        // 1. Skip leading whitespace
        while idx < chars.len() && char_class(chars[idx].1) == 0 {
            idx += 1;
        }
        
        if idx >= chars.len() {
            ed.set_cursor_from_byte_index(full_text.len());
            return;
        }

        let target_class = char_class(chars[idx].1);

        // 2. Move forward until right before the class changes or we hit whitespace
        while idx < chars.len() - 1 {
            let next_class = char_class(chars[idx + 1].1);
            if next_class != target_class || next_class == 0 {
                break;
            }
            idx += 1;
        }

        let target_byte = chars[idx].0;
        ed.set_cursor_from_byte_index(target_byte);
    }

    pub(super) fn handle_prepare_jump_g(ed: &mut Editor, _cmd: Command) {
        ed.pending_g = true;
    }

    pub(super) fn handle_move_buffer_start(ed: &mut Editor, _cmd: Command) {
        ed.cursor_row = 0;
        ed.cursor_col = 0;
        ed.pending_g = false; // Clean up the state
    }

    pub(super) fn handle_move_buffer_end(ed: &mut Editor, _cmd: Command) {
        let total_lines = ed.buffer.total_lines();
        ed.cursor_row = total_lines.saturating_sub(1);
        ed.snap_cursor_to_line_end();
        ed.pending_g = false; // Clean up the state just in case
    }
    // --- Search Mode Handlers ---
    pub(super) fn handle_append_search(ed: &mut Editor, cmd: Command) {
        if let Command::AppendSearch(c) = cmd {
                ed.search_buffer.push(c);
            }
    }

    pub(super) fn handle_backspace_search(ed: &mut Editor, _cmd: Command) {
        ed.search_buffer.pop();
        if ed.search_buffer.is_empty() {
            ed.mode = Mode::Normal;
        }
    }

    pub(super) fn handle_execute_search(ed: &mut Editor, _cmd: Command) {
        if ed.search_buffer.is_empty() {
            ed.mode = Mode::Normal;
            return;
        }

        // Start searching from exactly where the cursor is sitting
        let start_byte = ed.current_byte_index();
        
        if let Some(match_idx) = ed.buffer.search_forward(&ed.search_buffer, start_byte) {
            ed.set_cursor_from_byte_index(match_idx);
            ed.message = format!("Found: {}", ed.search_buffer);
        } else {
            ed.message = format!("E486: Pattern not found: {}", ed.search_buffer);
        }

        ed.mode = Mode::Normal;
    }

    // --- Command Handlers ---

    /// Handles the parsing and execution of the modal command bar (e.g., :w, :q)
    pub(super) fn handle_execute_command(ed: &mut Editor, _cmd: Command) {
        let raw_cmd = ed.command_buffer.trim().to_string();
        ed.command_buffer.clear();
        ed.mode = Mode::Normal;

        if raw_cmd.is_empty() {
            return;
        }

        // Parse the raw string into a strictly typed instruction, then execute it.
        match ExCommand::parse(&raw_cmd) {
            ExCommand::Write(path) => Self::execute_write(ed, path),
            ExCommand::Quit { force } => Self::execute_quit(ed, force),
            ExCommand::Edit { filepath, force } => Self::execute_edit(ed, filepath, force),
            ExCommand::JumpToLine(line) => Self::execute_jump(ed, line),
            ExCommand::BNext => Self::execute_bnext(ed), 
            ExCommand::BPrev => Self::execute_bprev(ed), 
            ExCommand::Ls => Self::execute_ls(ed),       
            ExCommand::BufferJump(id) => Self::execute_b_jump(ed, id),
            ExCommand::GlobalReplace(t,r,g) => Self::execute_global_replace(ed, &t, &r, g),
            ExCommand::LineReplace(t, r, g) => Self::execute_line_replace(ed, &t, &r, g),
            ExCommand::Version => {
                let version = env!("CARGO_PKG_VERSION");
                ed.message = format!("Strand v{}", version);
            }
            ExCommand::Unknown(cmd) => ed.message = format!("Not an editor command: {}", cmd),
        }
    }

    /// Extracts the text between the visual anchor and the cursor into the unnamed register
    pub(super) fn handle_yank(ed: &mut Editor, _cmd: Command) {
        let (start, end) = get_selection_bounds(ed);
        
        if start == end { return; }

        let full_text = ed.buffer.to_string();
        if let Some(target_str) = full_text.get(start..end) {
            // NEW: Check for a targeted register
            if let Some(reg) = ed.selected_register.take() {
                ed.registers.insert(reg, target_str.to_string());
                ed.message = format!("\"{} yanked", reg);
            } else {
                ed.yank_buffer = target_str.to_string();
                ed.message = format!("Yanked {} bytes", target_str.len());
            }
        }

        if ed.mode == Mode::Visual {
            ed.mode = Mode::Normal;
            ed.visual_anchor = None;
        }
    }

    pub(super) fn handle_paste(ed: &mut Editor, _cmd: Command) {
        // NEW: Pull from the target register, or the default buffer
        let text_to_paste = if let Some(reg) = ed.selected_register.take() {
            ed.registers.get(&reg).cloned().unwrap_or_default()
        } else {
            ed.yank_buffer.clone()
        };

        if text_to_paste.is_empty() {
            ed.message = "Nothing to paste".to_string();
            return;
        }

        let idx = ed.current_byte_index();
        let action = ed.apply_edit(idx, idx, &text_to_paste);
        ed.undo_stack.push(action);
        
        // Move cursor to the end of the pasted text
        ed.set_cursor_from_byte_index(idx + text_to_paste.len());
    }

    // --- 1. Text Insertion ---
    pub(super) fn handle_insert_text(ed: &mut Editor, cmd: Command) {
        if let Command::InsertText(text) = cmd {
            let start_idx = ed.current_byte_index();
            let action = ed.apply_edit(start_idx, start_idx, &text);
            ed.undo_stack.push(action);
            ed.redo_stack.clear();
        }
    }

    // --- 2. Deletions ---
    pub(super) fn handle_delete_backwards(ed: &mut Editor, _cmd: Command) {
        let current_idx = ed.current_byte_index();
        if current_idx > 0 {
            let start_idx = current_idx - 1;
            let action = ed.apply_edit(start_idx, current_idx, "");
            ed.undo_stack.push(action);
            ed.redo_stack.clear();
        }
    }

    pub(super) fn handle_delete_forward(ed: &mut Editor, _cmd: Command) {
        let start_idx = ed.current_byte_index();
        let max_bytes = ed.buffer.len_bytes();
        if start_idx < max_bytes {
            let action = ed.apply_edit(start_idx, start_idx + 1, "");
            ed.undo_stack.push(action);
            ed.redo_stack.clear();
        }
    }

    pub(super) fn handle_delete_range(ed: &mut Editor, cmd: Command) {
        if let Command::DeleteRange { start, end } = cmd {
            let action = ed.apply_edit(start, end, "");
            ed.undo_stack.push(action);
            ed.redo_stack.clear();
        }
    }

    // --- 3. Time Travel (Undo/Redo) ---
    pub(super) fn handle_undo(ed: &mut Editor, _cmd: Command) {
        if let Some(action) = ed.undo_stack.pop() {
            ed.buffer.replace_range(action.start, action.start + action.new_text.len(), &action.old_text);
            ed.cursor_row = action.old_cursor.0;
            ed.cursor_col = action.old_cursor.1;
            ed.redo_stack.push(action);
        }
    }

    pub(super) fn handle_redo(ed: &mut Editor, _cmd: Command) {
        if let Some(action) = ed.redo_stack.pop() {
            ed.buffer.replace_range(action.start, action.start + action.old_text.len(), &action.new_text);
            ed.cursor_row = action.new_cursor.0;
            ed.cursor_col = action.new_cursor.1;
            ed.undo_stack.push(action);
        }
    }

    // --- 4. Navigation Moves ---
    pub(super) fn handle_move_up(ed: &mut Editor, _cmd: Command) {
        ed.cursor_row = ed.cursor_row.saturating_sub(1);
        ed.snap_cursor_to_line_end();
    }

    pub(super) fn handle_move_down(ed: &mut Editor, _cmd: Command) {
        let total_lines = ed.buffer.total_lines();
        if ed.cursor_row < total_lines {
            ed.cursor_row += 1;
        }
        ed.snap_cursor_to_line_end();
    }

    pub(super) fn handle_move_left(ed: &mut Editor, _cmd: Command) {
        if ed.cursor_col > 0 {
            ed.cursor_col -= 1;
        } else if ed.cursor_row > 0 {
            ed.cursor_row -= 1;
            ed.cursor_col = ed.buffer.line_len(ed.cursor_row);
        }
    }

    pub(super) fn handle_move_right(ed: &mut Editor, _cmd: Command) {
        let line_len = ed.buffer.line_len(ed.cursor_row);
        if ed.cursor_col < line_len {
            ed.cursor_col += 1;
        } else if ed.cursor_row < ed.buffer.total_lines() {
            ed.cursor_row += 1;
            ed.cursor_col = 0;
        }
    }

    pub(super) fn handle_move_to_line_start(ed: &mut Editor, _cmd: Command) {
        ed.cursor_col = 0;
    }

    pub(super) fn handle_move_to_line_end(ed: &mut Editor, _cmd: Command) {
        let current_line_start = ed.buffer.line_to_index(ed.cursor_row);
        let next_line_start = ed.buffer.line_to_index(ed.cursor_row + 1);
        ed.cursor_col = next_line_start.saturating_sub(current_line_start).saturating_sub(1);
    }

    // --- 5. Modal State Management ---
    pub(super) fn handle_switch_mode(ed: &mut Editor, cmd: Command) {
        if let Command::SwitchMode(m) = cmd {
            if ed.mode == Mode::Insert && m != Mode::Insert {
                Self::handle_commit_insert_buffer(ed, Command::CommitInsertBuffer);
            }
            ed.mode = m;
            ed.command_buffer.clear();
            ed.message.clear();
            if ed.mode == Mode::Visual {
                ed.visual_anchor = Some(ed.current_byte_index());
            } else {
                ed.visual_anchor = None;
            }
        }
    }

    pub(super) fn handle_append_command(ed: &mut Editor, cmd: Command) {
        if let Command::AppendCommand(c) = cmd {
            ed.command_buffer.push(c);
        }
    }

    pub(super) fn handle_backspace_command(ed: &mut Editor, _cmd: Command) {
        ed.command_buffer.pop();
        if ed.command_buffer.is_empty() {
            ed.mode = Mode::Normal;
        }
    }

    // --- 6. Modal Insert Buffering ---
    pub(super) fn handle_buffer_char(ed: &mut Editor, cmd: Command) {
        if let Command::BufferChar(c) = cmd {
            ed.insert_buffer.push(c);
        }
    }

    pub(super) fn handle_buffer_backspace(ed: &mut Editor, _cmd: Command) {
        if !ed.insert_buffer.is_empty() {
            ed.insert_buffer.pop();
        } else {
            let current_idx = ed.current_byte_index();
            if current_idx > 0 {
                let start_idx = current_idx - 1;
                let action = ed.apply_edit(start_idx, current_idx, "");
                ed.undo_stack.push(action);
                ed.redo_stack.clear();
            }
        }
    }

    pub(super) fn handle_commit_insert_buffer(ed: &mut Editor, _cmd: Command) {
        if !ed.insert_buffer.is_empty() {
            let text_to_insert = std::mem::take(&mut ed.insert_buffer);
            let start_idx = ed.current_byte_index();
            let action = ed.apply_edit(start_idx, start_idx, &text_to_insert);
            ed.undo_stack.push(action);
            ed.redo_stack.clear();
        }
    }

    pub(super) fn handle_find_next(ed: &mut Editor, _cmd: Command) {
        if ed.search_buffer.is_empty() { return; }
        
        // Start exactly one byte past the current cursor to avoid getting stuck
        let start_byte = ed.current_byte_index().saturating_add(1);
        
        if let Some(match_idx) = ed.buffer.search_forward(&ed.search_buffer, start_byte) {
            ed.set_cursor_from_byte_index(match_idx);
        } else {
            // Wrap around to the top!
            if let Some(wrap_idx) = ed.buffer.search_forward(&ed.search_buffer, 0) {
                ed.set_cursor_from_byte_index(wrap_idx);
                ed.message = "Search wrapped to top".to_string();
            } else {
                ed.message = format!("E486: Pattern not found: {}", ed.search_buffer);
            }
        }
    }

    pub(super) fn handle_find_previous(ed: &mut Editor, _cmd: Command) {
        if ed.search_buffer.is_empty() { return; }
        
        let start_byte = ed.current_byte_index();
        
        if start_byte > 0 {
            if let Some(match_idx) = ed.buffer.search_backward(&ed.search_buffer, start_byte) {
                ed.set_cursor_from_byte_index(match_idx);
                return;
            }
        }
        
        // Wrap around to the bottom!
        let total_len = ed.buffer.len_bytes();
        if let Some(wrap_idx) = ed.buffer.search_backward(&ed.search_buffer, total_len) {
            ed.set_cursor_from_byte_index(wrap_idx);
            ed.message = "Search wrapped to bottom".to_string();
        } else {
            ed.message = format!("E486: Pattern not found: {}", ed.search_buffer);
        }
    }
}
