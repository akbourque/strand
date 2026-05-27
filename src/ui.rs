// src/ui.rs
use crossterm::{
    cursor,
    terminal::{self, ClearType},
    queue, execute,
};
use std::{io::{self, stdout, Stdout, Write}, task::Wake};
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
        queue!(stdout, cursor::Hide, cursor::MoveTo(0, 0))?;

        // 2. Delegate to specialized rendering pipelines
        Self::draw_viewport(&mut stdout, editor)?;
        Self::draw_status_bar(&mut stdout, editor)?;
        Self::draw_message_line(&mut stdout, editor)?;
        Self::place_cursor(&mut stdout, editor)?;

        // 3. Paint the frame atomically
        stdout.flush()?;
        Ok(())
    }

    // --- Private Rendering Pipelines ---
    // --- Viewport Render Helpers ---

    /// Temporarily splices uncommitted keystrokes into the viewport string
    fn apply_insert_illusion(editor: &Editor, viewport_text: &mut String) {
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
    }

    /// Determines the absolute byte boundaries of the current visual highlight
    fn calculate_visual_bounds(editor: &Editor) -> Option<(usize, usize)> {
        if editor.mode == Mode::Visual && editor.visual_anchor.is_some() {
            let anchor = editor.visual_anchor.unwrap();
            let current = editor.current_byte_index();
            Some((anchor.min(current), anchor.max(current)))
        } else {
            None
        }
    }

    /// Renders the left-hand column containing absolute line numbers
    fn draw_gutter(stdout: &mut Stdout, absolute_row: usize) -> io::Result<()> {
        use crossterm::style::{SetForegroundColor, Color, ResetColor, Print};
        queue!(
            stdout, 
            SetForegroundColor(Color::DarkGrey), 
            Print(format!("{:4} ", absolute_row)), 
            ResetColor
        )
    }

    /// Renders a single line of text, injecting reverse colors for visual selections 
    /// and yellow backgrounds for search matches.
    fn draw_text_line(
        stdout: &mut Stdout, 
        visible_line: &str, 
        visual_range: Option<(usize, usize)>, 
        absolute_byte_tracker: usize, 
        col_offset: usize,
        search_query: &str, // NEW: Pass the search buffer down
    ) -> io::Result<()> {
        use crossterm::style::{SetAttribute, Attribute, SetBackgroundColor, SetForegroundColor, Color, Print, ResetColor};
        
        // 1. Pre-calculate all local byte boundaries for the search matches in this specific line
        let mut search_matches = Vec::new();
        if !search_query.is_empty() {
            for (idx, _) in visible_line.match_indices(search_query) {
                search_matches.push((idx, idx + search_query.len()));
            }
        }

        let mut char_byte_offset = 0;
        for c in visible_line.chars() {
            let char_absolute_idx = absolute_byte_tracker + col_offset + char_byte_offset;
            
            // 2. Check State Intersections
            let is_visual = if let Some((v_start, v_end)) = visual_range {
                char_absolute_idx >= v_start && char_absolute_idx <= v_end
            } else {
                false
            };

            let is_search = search_matches.iter().any(|&(s, e)| char_byte_offset >= s && char_byte_offset < e);

            // 3. Render Hierarchy (Visual selection overrides Search highlighting)
            if is_visual {
                queue!(stdout, SetAttribute(Attribute::Reverse), Print(c), SetAttribute(Attribute::Reset))?;
            } else if is_search {
                queue!(stdout, SetBackgroundColor(Color::Yellow), SetForegroundColor(Color::Black), Print(c), ResetColor)?;
            } else {
                queue!(stdout, Print(c))?;
            }
            
            char_byte_offset += c.len_utf8();
        }
        
        Ok(())
    }

    fn draw_viewport(stdout: &mut Stdout, editor: &Editor) -> io::Result<()> {
        let display_rows = editor.screen_rows.saturating_sub(2);
        let end_row = editor.row_offset + display_rows;
        let mut viewport_text = editor.buffer.read_line_range(editor.row_offset, end_row);

        // 1. Prepare the render state
        Self::apply_insert_illusion(editor, &mut viewport_text);
        let visual_range = Self::calculate_visual_bounds(editor);

        let mut absolute_byte_tracker = editor.buffer.line_to_index(editor.row_offset);
        let gutter_width = 5;
        let effective_cols = editor.screen_cols.saturating_sub(gutter_width);

        // NEW: Track how many lines we actually draw
        let mut lines_drawn = 0;

        // 2. Render line by line
        for (i, line) in viewport_text.split('\n').enumerate() {
            if i >= display_rows { break; }

            // Clamp horizontal scrolling
            let visible_line = if line.len() > editor.col_offset {
                let end = (editor.col_offset + effective_cols).min(line.len());
                &line[editor.col_offset..end]
            } else {
                ""
            };

            queue!(stdout, cursor::MoveTo(0, i as u16))?;

            // Delegate drawing logic
            let absolute_row = editor.row_offset + i + 1;
            Self::draw_gutter(stdout, absolute_row)?;
            Self::draw_text_line(stdout, visible_line, visual_range, absolute_byte_tracker, editor.col_offset, &editor.search_buffer)?;

            // NEW: Erase any ghost characters left over on the right side of this specific line
            queue!(stdout, terminal::Clear(ClearType::UntilNewLine))?;

            absolute_byte_tracker += line.len() + 1;
            lines_drawn += 1;
        }

        // NEW: If the document is short, erase any leftover text on the empty lines below it
        for i in lines_drawn..display_rows {
            queue!(stdout, cursor::MoveTo(0, i as u16), terminal::Clear(ClearType::UntilNewLine))?;
        }
        
        Ok(())
    }

    fn draw_status_bar(stdout: &mut Stdout, editor: &Editor) -> io::Result<()> {
        use crossterm::style::{SetBackgroundColor, SetForegroundColor, Color, ResetColor, Print};
        
        // Render on the SECOND to last line
        let status_y = editor.screen_rows.saturating_sub(2) as u16;
        queue!(stdout, cursor::MoveTo(0, status_y))?;

        // Format the document info
        let file_display = editor.filepath.as_deref().unwrap_or("[No Name]");
        let dirty_marker = if editor.buffer.is_dirty { " [+]" } else { "" };
        let doc_info = format!("{}{} | {}:{}", file_display, dirty_marker, editor.cursor_row + 1, editor.cursor_col + 1);

        // Even in Command or Search mode, the status bar shows exactly what mode you are in!
        let (mode_str, bg_color, fg_color) = match editor.mode {
            Mode::Normal => (" NORMAL ", Color::DarkGrey, Color::White),
            Mode::Insert => (" INSERT ", Color::Blue, Color::White),
            Mode::Visual => (" VISUAL ", Color::Cyan, Color::Black),
            Mode::Command => (" COMMAND ", Color::Magenta, Color::White),
            Mode::Search => (" SEARCH ", Color::Yellow, Color::Black),
        };

        let left_text = format!("{}| {}", mode_str, doc_info);

        // Prevent terminal wrapping panics
        let safe_text = if left_text.chars().count() > editor.screen_cols {
            left_text.chars().take(editor.screen_cols).collect::<String>()
        } else {
            left_text
        };

        // Pad with spaces to fill the entire width
        let padding_len = editor.screen_cols.saturating_sub(safe_text.chars().count());
        let padded_status = format!("{}{}", safe_text, " ".repeat(padding_len));

        queue!(
            stdout,
            SetBackgroundColor(bg_color),
            SetForegroundColor(fg_color),
            Print(padded_status),
            ResetColor
        )?;
        Ok(())
    }

    fn draw_message_line(stdout: &mut Stdout, editor: &Editor) -> io::Result<()> {
        use crossterm::style::{Print, ResetColor};
        
        // Render on the VERY LAST line
        let message_y = editor.screen_rows.saturating_sub(1) as u16;
        
        // Instantly wipe whatever was on the message line previously
        queue!(stdout, cursor::MoveTo(0, message_y), terminal::Clear(ClearType::CurrentLine))?;

        // Print interactive prompts or ephemeral messages in plain terminal text
        if editor.mode == Mode::Command {
            queue!(stdout, Print(format!(":{}", editor.command_buffer)))?;
        } else if editor.mode == Mode::Search {
            queue!(stdout, Print(format!("/{}", editor.search_buffer)))?;
        } else if !editor.message.is_empty() {
            queue!(stdout, Print(&editor.message))?;
        }

        Ok(())
    }

    fn place_cursor(stdout: &mut Stdout, editor: &Editor) -> io::Result<()> {
        // Import the style command
        use crossterm::cursor::{self, SetCursorStyle};

        // 1. Determine the ideal cursor shape and blink state for the current mode
        let cursor_style = match editor.mode {
            Mode::Normal => SetCursorStyle::BlinkingBlock, // Standard Vim block
            Mode::Insert => SetCursorStyle::BlinkingBar,                // Thin typing cursor
            Mode::Command | Mode::Search => SetCursorStyle::BlinkingUnderScore,
            Mode::Visual => SetCursorStyle::BlinkingUnderScore,
        };

        // 2. Queue the style update to the terminal emulator
        queue!(stdout, cursor_style)?;
        let status_y = editor.screen_rows.saturating_sub(1) as u16;

        if editor.mode == Mode::Command {
            let cmd_cursor_x = (editor.command_buffer.len() + 1) as u16; 
            queue!(stdout, cursor::MoveTo(cmd_cursor_x, status_y), cursor::Show)?;
            return Ok(());
        } else if editor.mode == Mode::Search {
            // NEW: Add search prompt cursor placement
            let search_cursor_x = (editor.search_buffer.len() + 1) as u16;
            queue!(stdout, cursor::MoveTo(search_cursor_x, status_y), cursor::Show)?;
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
