use super::*;

/// The parsed, type-safe representation of a user's command bar input
pub enum ExCommand {
    Write(Option<String>),
    Quit {
        force: bool,
    },
    Edit {
        filepath: Option<String>,
        force: bool,
    },
    JumpToLine(usize),
    BNext,
    BPrev,
    Ls,
    BufferJump(usize),
    GlobalReplace(String, String, bool),
    LineReplace(String, String, bool),
    Version,
    Unknown(String),
}

impl ExCommand {
    /// Pure function: Converts a raw string into a strictly typed ExCommand
    pub(super) fn parse(raw: &str) -> Self {
        let raw = raw.trim();
        if raw == "version" {
            return ExCommand::Version;
        }
        // Forgiving parser for both %s/ and s/
        if raw.starts_with("%s/") || raw.starts_with("s/") {
            let is_all_lines = raw.starts_with("%");
            let prefix_len = if is_all_lines { 3 } else { 2 };
            let body = &raw[prefix_len..]; // Strip the prefix

            // Split by '/' to handle missing trailing slashes
            let parts: Vec<&str> = body.split('/').collect();
            if parts.len() >= 2 {
                let target = parts[0].to_string();
                let replacement = parts[1].to_string();
                // Check if the 3rd part exists and contains 'g'
                let is_global = parts.get(2).map_or(false, |&flags| flags.contains('g'));
                
                if is_all_lines {
                    return ExCommand::GlobalReplace(target, replacement, is_global);
                } else {
                    return ExCommand::LineReplace(target, replacement, is_global);
                }
            } else {
                return ExCommand::Unknown("Malformed replace command.".to_string());
            }
        }

        let parts: Vec<&str> = raw.split_whitespace().collect();
        if parts.is_empty() {
            return ExCommand::Unknown("".to_string());
        }

        match parts[0] {
            "w" | "write" => ExCommand::Write(parts.get(1).map(|s| s.to_string())),
            "q" | "quit" => ExCommand::Quit { force: false },
            "q!" => ExCommand::Quit { force: true },
            "e" | "edit" => ExCommand::Edit {
                filepath: parts.get(1).map(|s| s.to_string()),
                force: false,
            },
            "e!" => ExCommand::Edit {
                filepath: parts.get(1).map(|s| s.to_string()),
                force: true,
            },
            "bn" | "bnext" => ExCommand::BNext,
            "bp" | "bprev" => ExCommand::BPrev,
            "ls" | "buffers" => ExCommand::Ls,
            "b" | "buffer" => {
                if let Some(num_str) = parts.get(1) {
                    if let Ok(num) = num_str.parse::<usize>() {
                        return ExCommand::BufferJump(num);
                    }
                }
                ExCommand::Unknown(raw.to_string())
            }
            cmd if cmd.parse::<usize>().is_ok() => ExCommand::JumpToLine(cmd.parse().unwrap()),
            _ => ExCommand::Unknown(parts[0].to_string()),
        }
    }
}
impl Editor {
   pub(super) fn execute_global_replace(ed: &mut Editor, target: &str, replacement: &str, global: bool) {
        if target.is_empty() {
            ed.message = "E474: Invalid argument".to_string();
            return;
        }

        let original_row = ed.cursor_row;
        let original_col = ed.cursor_col;
        let total_lines = ed.buffer.total_lines();
        let mut match_count = 0;
        let mut line_count = 0;

        // Iterate backwards from the bottom of the file to the top
        for row in (0..total_lines).rev() {
            let line_start = ed.buffer.line_to_index(row);
            let line_text = ed.buffer.read_line_range(row, row + 1);
            
            if line_text.contains(target) {
                line_count += 1;
                
                // Find all exact byte indices of the target word on this line
                let mut matches: Vec<usize> = line_text.match_indices(target).map(|(idx, _)| idx).collect();
                
                // If the user didn't provide the 'g' flag, only replace the very first occurrence
                if !global && !matches.is_empty() {
                    matches.truncate(1); 
                }
                
                // Iterate the matches right-to-left so replacing one doesn't shift the others!
                for match_idx in matches.into_iter().rev() {
                    let absolute_start = line_start + match_idx;
                    let absolute_end = absolute_start + target.len();
                    
                    let action = ed.apply_edit(absolute_start, absolute_end, replacement);
                    ed.undo_stack.push(action);
                    match_count += 1;
                }
            }
        }

        ed.cursor_row = original_row;
        ed.cursor_col = original_col;

        if match_count > 0 {
            ed.message = format!("Replaced {} occurrences across {} lines", match_count, line_count);
        } else {
            ed.message = format!("E486: Pattern not found: {}", target);
        }
    } 

    pub(super) fn execute_line_replace(ed: &mut Editor, target: &str, replacement: &str, global: bool) {
        if target.is_empty() {
            ed.message = "E474: Invalid argument".to_string();
            return;
        }

        // Stash the user's cursor
        let original_row = ed.cursor_row;
        let original_col = ed.cursor_col;

        let row = ed.cursor_row;
        let line_start = ed.buffer.line_to_index(row);
        let line_text = ed.buffer.read_line_range(row, row + 1);
        
        let mut match_count = 0;

        if line_text.contains(target) {
            let mut matches: Vec<usize> = line_text.match_indices(target).map(|(idx, _)| idx).collect();
            
            if !global && !matches.is_empty() {
                matches.truncate(1); 
            }
            
            for match_idx in matches.into_iter().rev() {
                let absolute_start = line_start + match_idx;
                let absolute_end = absolute_start + target.len();
                
                let action = ed.apply_edit(absolute_start, absolute_end, replacement);
                ed.undo_stack.push(action);
                match_count += 1;
            }
        }

        // Restore the user's cursor
        ed.cursor_row = original_row;
        ed.cursor_col = original_col;

        if match_count > 0 {
            ed.message = format!("Replaced {} occurrences", match_count);
        } else {
            ed.message = format!("E486: Pattern not found: {}", target);
        }
    }

    // --- ExCommand Execution Handlers ---
    pub(super) fn execute_write(ed: &mut Editor, target_path: Option<String>) {
        let final_path = target_path.or_else(|| ed.filepath.clone());

        if let Some(path) = final_path {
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

    pub(super) fn execute_quit(ed: &mut Editor, force: bool) {
        // If the user explicitly forces the quit, bypass all safety checks
        if force {
            ed.should_quit = true;
            return;
        }

        // 1. Check the currently active buffer
        if ed.buffer.is_dirty {
            ed.message = "E37: No write since last change (add ! to override)".to_string();
            return;
        }

        // 2. Check the background stash
        for b in ed.alternate_buffers.iter() {
            if b.buffer.is_dirty {
                use std::path::Path;
                let filename = b
                    .filepath
                    .as_deref()
                    .and_then(|p| Path::new(p).file_name())
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default();

                // Mimic Vim's specific error code for background buffers
                ed.message = format!(
                    "E162: No write since last change for buffer \"{}\"",
                    filename
                );
                return;
            }
        }

        // 3. If all explicit safety checks pass, authorize the shutdown
        ed.should_quit = true;
    }

    pub(super) fn execute_edit(ed: &mut Editor, target_path: Option<String>, force: bool) {
        if target_path.is_none() {
            ed.message = "E32: No file name".to_string();
            return;
        }

        // if ed.buffer.is_dirty && !force {
        //     ed.message = "E37: No write since last change (add ! to override)".to_string();
        //     return;
        // }

        let raw_filepath = target_path.unwrap();

        // NEW: Resolve the absolute path exactly once at load time.
        // If current_dir fails for some OS reason, we safely fall back to the raw string.
        let absolute_path = std::env::current_dir()
            .map(|cwd| cwd.join(&raw_filepath).to_string_lossy().into_owned())
            .unwrap_or(raw_filepath.clone());

        match crate::rope::BTreeRope::from_file(&raw_filepath) {
            Ok(new_buffer) => {
                let is_empty_unnamed =
                    ed.filepath.is_none() && !ed.buffer.is_dirty && ed.buffer.len_bytes() == 0;
                if !is_empty_unnamed {
                    let current = ed.stash_current_buffer();
                    ed.alternate_buffers.push_back(current);
                }

                ed.buffer = new_buffer;
                ed.active_buffer_id = ed.next_buffer_id;
                ed.next_buffer_id += 1;
                ed.filepath = Some(absolute_path.clone()); // Lock in the full path!
                ed.cursor_row = 0;
                ed.cursor_col = 0;
                ed.row_offset = 0;
                ed.col_offset = 0;
                ed.undo_stack.clear();
                ed.redo_stack.clear();
                ed.message = format!("\"{}\" loaded", absolute_path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let is_empty_unnamed =
                    ed.filepath.is_none() && !ed.buffer.is_dirty && ed.buffer.len_bytes() == 0;
                if !is_empty_unnamed {
                    let current = ed.stash_current_buffer();
                    ed.alternate_buffers.push_back(current);
                }
                ed.active_buffer_id = ed.next_buffer_id;
                ed.next_buffer_id += 1;
                ed.buffer = crate::rope::BTreeRope::new();
                ed.filepath = Some(absolute_path.clone()); // Lock in the full path!
                ed.cursor_row = 0;
                ed.cursor_col = 0;
                ed.row_offset = 0;
                ed.col_offset = 0;
                ed.undo_stack.clear();
                ed.redo_stack.clear();
                ed.message = format!("\"{}\" [New File]", absolute_path);
            }
            Err(e) => ed.message = format!("Error loading file: {}", e),
        }
    }

    pub(super) fn execute_jump(ed: &mut Editor, target_line: usize) {
        let total_lines = ed.buffer.total_lines();
        let safe_line = target_line.saturating_sub(1).min(total_lines);
        ed.cursor_row = safe_line;
        ed.cursor_col = 0;
    }

    pub(super) fn execute_bnext(ed: &mut Editor) {
        if ed.alternate_buffers.is_empty() {
            ed.message = "No other buffers".to_string();
            return;
        }

        let current = ed.stash_current_buffer();
        ed.alternate_buffers.push_back(current); // Push to the back

        let next = ed.alternate_buffers.pop_front().unwrap(); // Pull from the front
        ed.restore_buffer(next);

        ed.message = format!(
            "Switched to {}",
            ed.filepath.as_deref().unwrap_or("[No Name]")
        );
    }

    pub(super) fn execute_bprev(ed: &mut Editor) {
        if ed.alternate_buffers.is_empty() {
            ed.message = "No other buffers".to_string();
            return;
        }

        let current = ed.stash_current_buffer();
        ed.alternate_buffers.push_front(current); // Push to the front

        let prev = ed.alternate_buffers.pop_back().unwrap(); // Pull from the back
        ed.restore_buffer(prev);

        ed.message = format!(
            "Switched to {}",
            ed.filepath.as_deref().unwrap_or("[No Name]")
        );
    }

    pub(super) fn execute_ls(ed: &mut Editor) {
        use std::path::Path;

        let extract_name = |path_opt: &Option<String>| -> String {
            path_opt
                .as_deref()
                .and_then(|p| Path::new(p).file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "[No Name]".to_string())
        };

        // Gather all buffers into a sortable list
        let mut all_buffers = Vec::new();

        // Push the active buffer
        all_buffers.push((
            ed.active_buffer_id,
            format!("*{}", extract_name(&ed.filepath)),
        ));

        // Push the background buffers
        for b in &ed.alternate_buffers {
            all_buffers.push((b.id, extract_name(&b.filepath)));
        }

        // Sort them by their immutable ID
        all_buffers.sort_by_key(|b| b.0);

        let formatted: Vec<String> = all_buffers
            .into_iter()
            .map(|(id, name)| format!("{}: {}", id, name))
            .collect();

        ed.message = format!("Buffers: {}", formatted.join(" | "));
    }

    pub(super) fn execute_b_jump(ed: &mut Editor, target_id: usize) {
        if target_id == ed.active_buffer_id {
            ed.message = format!("Already in buffer {}", target_id);
            return;
        }

        // Search the background queue for the matching immutable ID
        let target_idx = ed.alternate_buffers.iter().position(|b| b.id == target_id);

        match target_idx {
            Some(idx) => {
                let current = ed.stash_current_buffer();
                let next = std::mem::replace(&mut ed.alternate_buffers[idx], current);
                ed.restore_buffer(next);

                use std::path::Path;
                let filename = ed
                    .filepath
                    .as_deref()
                    .and_then(|p| Path::new(p).file_name())
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default();

                ed.message = format!("Switched to {}", filename);
            }
            None => {
                ed.message = format!("E86: Buffer {} does not exist", target_id);
            }
        }
    }
}
