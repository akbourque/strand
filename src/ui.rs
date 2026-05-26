// src/ui.rs
use crossterm::{
    cursor,
    terminal::{self, ClearType},
    queue, execute,
};
use std::io::{self, stdout, Stdout, Write};
use crate::editor::Editor;
use crate::command::Mode;

pub struct TerminalUI;

impl TerminalUI {
    pub fn setup() -> io::Result<()> {
        terminal::enable_raw_mode()?;
        execute!(stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        Ok(())
    }

    pub fn teardown() -> io::Result<()> {
        execute!(stdout(), terminal::LeaveAlternateScreen, cursor::Show)?;
        terminal::disable_raw_mode()?;
        Ok(())
    }

    /// The new, highly readable orchestrator method.
    pub fn draw(editor: &Editor) -> io::Result<()> {
        let mut stdout = stdout();
        
        // 1. Reset the canvas
        queue!(stdout, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0))?;

        // 2. Delegate to specialized rendering pipelines
        Self::draw_viewport(&mut stdout, editor)?;
        Self::draw_status_bar(&mut stdout, editor)?;
        Self::place_cursor(&mut stdout, editor)?;

        // 3. Paint the frame atomically
        stdout.flush()?;
        queue!(stdout, cursor::Hide)?;
        
        Ok(())
    }

    // --- Private Rendering Pipelines ---

    fn draw_viewport(stdout: &mut Stdout, editor: &Editor) -> io::Result<()> {
        use crossterm::style::{SetAttribute, Attribute, Print};

        let display_rows = editor.screen_rows.saturating_sub(1); 
        let end_row = editor.row_offset + display_rows;
        let mut viewport_text = editor.buffer.read_line_range(editor.row_offset, end_row);
        
        // The Insert Illusion
        if editor.mode == Mode::Insert && !editor.insert_buffer.is_empty() {
            let absolute_cursor = editor.current_byte_index();
            let viewport_start = editor.buffer.line_to_index(editor.row_offset);
            
            if absolute_cursor >= viewport_start {
                let local_idx = absolute_cursor - viewport_start;
                if local_idx <= viewport_text.len() {
                    viewport_text.insert_str(local_idx, &editor.insert_buffer);
                }
            }
        }

        // --- NEW: Calculate the visual highlight bounds ---
        let visual_range = if editor.mode == Mode::Visual && editor.visual_anchor.is_some() {
            let anchor = editor.visual_anchor.unwrap();
            let current = editor.current_byte_index();
            // User could have dragged up OR down, so we min/max the boundaries
            Some((anchor.min(current), anchor.max(current)))
        } else {
            None
        };

        // Track exactly where we are in the real document as we iterate
        let mut absolute_byte_tracker = editor.buffer.line_to_index(editor.row_offset);

        // Draw the text (using split('\n') instead of lines() to preserve trailing empty lines)
        for (i, line) in viewport_text.split('\n').enumerate() {
            if i >= display_rows { break; }

            let gutter_width = 5;
            let effective_cols = editor.screen_cols.saturating_sub(gutter_width);

            let visible_line = if line.len() > editor.col_offset {
                let end = (editor.col_offset + effective_cols).min(line.len());
                &line[editor.col_offset..end]
            } else {
                ""
            };

            queue!(stdout, cursor::MoveTo(0, i as u16))?;

            // --- Print the Absolute Line Number ---
            use crossterm::style::{SetForegroundColor, Color, ResetColor};
            let absolute_row = editor.row_offset + i + 1; // 1-indexed for humans
            queue!(
                stdout, 
                SetForegroundColor(Color::DarkGrey), 
                Print(format!("{:4} ", absolute_row)), 
                ResetColor
            )?;

            if let Some((v_start, v_end)) = visual_range {
                // Just-In-Time Color Injection for Visual Mode!
                let mut char_byte_offset = 0;
                for c in visible_line.chars() {
                    let char_absolute_idx = absolute_byte_tracker + editor.col_offset + char_byte_offset;
                    
                    if char_absolute_idx >= v_start && char_absolute_idx <= v_end {
                        // Flip colors, print char, reset colors immediately
                        queue!(stdout, SetAttribute(Attribute::Reverse), Print(c), SetAttribute(Attribute::Reset))?;
                    } else {
                        queue!(stdout, Print(c))?;
                    }
                    char_byte_offset += c.len_utf8(); // Safely advance by the UTF-8 byte length
                }
            } else {
                // Normal high-speed line rendering
                queue!(stdout, Print(visible_line))?;
            }

            // Advance the tracker by the line length PLUS the newline character we split on
            absolute_byte_tracker += line.len() + 1;
        }
        
        Ok(())
    }

    fn draw_status_bar(stdout: &mut Stdout, editor: &Editor) -> io::Result<()> {
        let status_y = editor.screen_rows.saturating_sub(1) as u16;
        queue!(stdout, cursor::MoveTo(0, status_y))?;
        
        let file_display = editor.filepath.as_deref().unwrap_or("[No Name]");
        let dirty_marker = if editor.buffer.is_dirty { " [+]" } else { "" };
        let doc_info = format!("{}{} ", file_display, dirty_marker);

        match editor.mode {
            Mode::Normal => {
                if !editor.message.is_empty() {
                    queue!(stdout, crossterm::style::Print(&editor.message))?;
                } else {
                    queue!(stdout, crossterm::style::Print(format!(" NORMAL | {}", doc_info)))?;
                }
            }
            Mode::Insert => queue!(stdout, crossterm::style::Print(format!(" INSERT | {}", doc_info)))?,
            Mode::Command => queue!(stdout, crossterm::style::Print(format!(":{}", editor.command_buffer)))?,
            
            // --- NEW: High-Visibility Visual Mode Status ---
            Mode::Visual => {
                use crossterm::style::{SetBackgroundColor, SetForegroundColor, Color, ResetColor, Print};
                queue!(
                    stdout, 
                    SetBackgroundColor(Color::Cyan), // Or Color::Yellow, Color::White, etc.
                    SetForegroundColor(Color::Black),
                    Print(format!(" VISUAL | {}", doc_info)),
                    ResetColor // ALWAYS reset so it doesn't bleed into the next frame!
                )?;
            }
        };
        
        Ok(())
    }

    fn place_cursor(stdout: &mut Stdout, editor: &Editor) -> io::Result<()> {
        let status_y = editor.screen_rows.saturating_sub(1) as u16;

        if editor.mode == Mode::Command {
            let cmd_cursor_x = (editor.command_buffer.len() + 1) as u16; 
            queue!(stdout, cursor::MoveTo(cmd_cursor_x, status_y), cursor::Show)?;
            return Ok(());
        }

        // Calculate visual cursor shift for uncommitted text
        let mut visual_row = editor.cursor_row;
        let mut visual_col = editor.cursor_col;

        if editor.mode == Mode::Insert {
            let newlines = editor.insert_buffer.bytes().filter(|&b| b == b'\n').count();
            visual_row += newlines;
            if newlines > 0 {
                visual_col = editor.insert_buffer.split('\n').last().unwrap_or("").len();
            } else {
                visual_col += editor.insert_buffer.len();
            }
        }

        let gutter_width = 5; // NEW: Match the viewport offset
        let screen_x = (visual_col.saturating_sub(editor.col_offset) + gutter_width) as u16;
        let screen_y = (visual_row.saturating_sub(editor.row_offset)) as u16;
        
        queue!(stdout, cursor::MoveTo(screen_x, screen_y), cursor::Show)?;
        
        Ok(())
    }
}
