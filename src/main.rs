// src/main.rs
use std::io;
use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use strand::editor::Editor;
use strand::ui::TerminalUI;

fn main() -> io::Result<()> {
    // 1. Hijack the terminal and enter Raw Mode
    TerminalUI::setup()?;

    // Fetch the physical width and height of the terminal window
    let (cols, rows) = crossterm::terminal::size()?;
    
    // 2. Pass them into the brain!
    let mut editor = Editor::new(cols as usize, rows as usize);

    // 3. The strand driver.
    loop {
        // Paint the current state of the text and cursor to the screen
        TerminalUI::draw(&editor)?;

        // Block and wait for ANY terminal event (Keys, Mouse, or Resize)
        match event::read()? {
            Event::Key(key_event) => {
                // Hard-kill switch (always active just in case)
                if key_event.code == KeyCode::Char('c') && key_event.modifiers.contains(KeyModifiers::CONTROL) {
                    break;
                }

                // Feed the raw hardware event directly into the engine's router!
                editor.process_keypress(key_event.code, key_event.modifiers);

                // Check if the editor requested a clean shutdown via the command bar
                if editor.should_quit {
                    break;
                }
            }
            Event::Resize(cols, rows) => {
                editor.resize_screen(cols as usize, rows as usize);
            }
            _ => {}
        }
    }

    // 4. Politely restore the user's terminal before exiting.
    // If we crash or forget this, the terminal stays in Raw Mode and looks broken.
    TerminalUI::teardown()?;
    Ok(())
}
