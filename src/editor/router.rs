use super::*;

impl Editor {
    /// The new grand central station for keyboard input.
    pub fn process_keypress(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        let combo = KeyCombo { code, modifiers };

        // --- Named Register Sequence Interception ---
        if self.mode == Mode::Normal || self.mode == Mode::Visual {
            // 2. We are waiting for the register name (e.g., 'a')
            if self.awaiting_register {
                if let KeyCode::Char(c) = code {
                    self.selected_register = Some(c);
                }
                self.awaiting_register = false;
                return; // Consume the keystroke and wait for the action (y/p)
            }

            // 1. We just pressed the double quote key
            if combo == KeyCombo::unmodified(KeyCode::Char('"')) {
                self.awaiting_register = true;
                return; // Consume the keystroke and wait for the name
            }
        }

        let mut cmd_to_execute = None;

        if self.mode == Mode::Normal && self.pending_g {
            if combo == KeyCombo::unmodified(KeyCode::Char('g')) {
                cmd_to_execute = Some(Command::MoveToBufferStart);
            } else {
                // Abort the sequence if they typed anything else
                self.pending_g = false; 
            }
        }

       // 1. Resolve the keystroke into a strict Command based on the current Mode
       if cmd_to_execute.is_none() {
           cmd_to_execute =  match self.mode {
                Mode::Normal => self.keymap.normal.get(&combo).cloned(),
                Mode::Visual => self.keymap.visual.get(&combo).cloned(),
                Mode::Insert => self.resolve_insert_key(&combo, code, modifiers),
                Mode::Command => self.resolve_command_key(&combo, code, modifiers),
                Mode::Search => self.resolve_search_key(&combo, code, modifiers),
            };
        }

        // 2. Execute the resolved command
        if let Some(cmd) = cmd_to_execute.clone() {
            
            // --- The Illusion Flush ---
            // If we are in Insert mode and do ANYTHING besides standard typing, 
            // commit the unwritten text to the B-Tree first so the cursor updates!
            if self.mode == Mode::Insert {
                if !matches!(cmd, Command::BufferChar(_) | Command::BufferBackspace | Command::CommitInsertBuffer) {
                    Editor::handle_commit_insert_buffer(self, Command::CommitInsertBuffer);
                }
            }

            if let Some(&handler) = self.registry.get(&std::mem::discriminant(&cmd)) {
                handler(self, cmd);
            }
        }

        self.scroll();
    }

    /// This serves as our clean configuration table.
    /// To add a new command to Strand, you just map the Enum to a function pointer here.
    pub(super) fn initialize_registry(&mut self) {
        // --- 1. Text Insertion ---
        self.register_command(Command::InsertText(String::new()), Editor::handle_insert_text);
        // self.register_command(Command::InsertChar(' '), Editor::handle_insert_char);

        // --- 2. Deletions ---
        self.register_command(Command::DeleteBackwards, Editor::handle_delete_backwards);
        self.register_command(Command::DeleteForward, Editor::handle_delete_forward);
        self.register_command(Command::DeleteRange { start: 0, end: 0 }, Editor::handle_delete_range);

        // --- 3. Time Travel (Undo/Redo) ---
        self.register_command(Command::Undo, Editor::handle_undo);
        self.register_command(Command::Redo, Editor::handle_redo);

        // --- 4. Navigation Moves (Bounds Checked!) ---
        self.register_command(Command::MoveUp, Editor::handle_move_up);
        self.register_command(Command::MoveDown, Editor::handle_move_down);
        self.register_command(Command::MoveLeft, Editor::handle_move_left);
        self.register_command(Command::MoveRight, Editor::handle_move_right);
        self.register_command(Command::MoveToLineStart, Editor::handle_move_to_line_start);
        self.register_command(Command::MoveToLineEnd, Editor::handle_move_to_line_end);
        self.register_command(Command::PrepareJumpG, Editor::handle_prepare_jump_g);
        self.register_command(Command::MoveToBufferStart, Editor::handle_move_buffer_start);
        self.register_command(Command::MoveToBufferEnd, Editor::handle_move_buffer_end);
        self.register_command(Command::MoveWordForward, Editor::handle_move_word_forward);
        self.register_command(Command::MoveWordBackward, Editor::handle_move_word_backward);
        self.register_command(Command::MoveWordEnd, Editor::handle_move_word_end);
        self.register_command(Command::OpenLineAbove, Editor::handle_open_line_above);
        self.register_command(Command::OpenLineBelow, Editor::handle_open_line_below);
        self.register_command(Command::JoinLines, Editor::handle_join_lines);
        self.register_command(Command::InsertNewLine, Editor::handle_smart_newline);

        // --- 5. Modal State Management ---
        self.register_command(Command::SwitchMode(Mode::Normal), Editor::handle_switch_mode);
        self.register_command(Command::AppendCommand(' '), Editor::handle_append_command);
        self.register_command(Command::BackspaceCommand, Editor::handle_backspace_command);
        self.register_command(Command::ExecuteCommand, Editor::handle_execute_command);

        // --- 6. Modal Insert Buffering ---
        self.register_command(Command::BufferChar(' '), Editor::handle_buffer_char);
        self.register_command(Command::BufferBackspace, Editor::handle_buffer_backspace);
        self.register_command(Command::CommitInsertBuffer, Editor::handle_commit_insert_buffer);

        // --- 7. Registers & Clipboard ---
        self.register_command(Command::Yank, Editor::handle_yank);
        self.register_command(Command::Paste, Editor::handle_paste);

        // --- 8. Search ---
        self.register_command(Command::AppendSearch(' '), Editor::handle_append_search);
        self.register_command(Command::BackspaceSearch, Editor::handle_backspace_search);
        self.register_command(Command::ExecuteSearch, Editor::handle_execute_search);
        self.register_command(Command::FindNext, Editor::handle_find_next);
        self.register_command(Command::FindPrevious, Editor::handle_find_previous);

        // -- 9. Misc ---
        self.register_command(Command::ToggleCase, Editor::handle_toggle_case);
        self.register_command(Command::ShiftRight, Editor::handle_shift_right);
        self.register_command(Command::ShiftLeft, Editor::handle_shift_left);
    }

    pub(super) fn resolve_insert_key(&self, combo: &KeyCombo, code: KeyCode, modifiers: KeyModifiers) -> Option<Command> {
        if let Some(cmd) = self.keymap.insert.get(combo).cloned() {
            return Some(cmd);
        }
        
        // Fallback: If it's a standard typing character, generate an InsertChar command
        if modifiers.is_empty() || modifiers == KeyModifiers::SHIFT {
            if let KeyCode::Char(c) = code {
                return Some(Command::BufferChar(c));
            }
        }
        None
    }

    pub(super) fn resolve_command_key(&self, combo: &KeyCombo, code: KeyCode, modifiers: KeyModifiers) -> Option<Command> {
        if let Some(cmd) = self.keymap.command.get(combo).cloned() {
            return Some(cmd);
        }

        if modifiers.is_empty() || modifiers == KeyModifiers::SHIFT {
            if let KeyCode::Char(c) = code {
                return Some(Command::AppendCommand(c));
            }
        }
        None
    }

    pub(super) fn resolve_search_key(&self, combo: &KeyCombo, code: KeyCode, modifiers: KeyModifiers) -> Option<Command> {
        if let Some(cmd) = self.keymap.search.get(combo).cloned() {
            return Some(cmd);
        }

        if modifiers.is_empty() || modifiers == KeyModifiers::SHIFT {
            if let KeyCode::Char(c) = code {
                return Some(Command::AppendSearch(c));
            }
        }
        None
    }
}
