// src/keymap.rs
use std::collections::HashMap;
use crossterm::event::{KeyCode, KeyModifiers};
use crate::{Command, command::Mode};

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct KeyCombo {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeyCombo {
    pub fn unmodified(code: KeyCode) -> Self {
        Self { code, modifiers: KeyModifiers::empty() }
    }
    pub fn with_ctrl(code: KeyCode) -> Self {
        Self { code, modifiers: KeyModifiers::CONTROL }
    }
    pub fn with_shift(code: KeyCode) -> Self {
        Self { code, modifiers: KeyModifiers::SHIFT }
    }
}

pub struct KeyMap {
    pub normal: HashMap<KeyCombo, Command>,
    pub insert: HashMap<KeyCombo, Command>,
    pub command: HashMap<KeyCombo, Command>,
    pub visual: HashMap<KeyCombo, Command>,
    pub search: HashMap<KeyCombo, Command>,
}

impl KeyMap {
    pub fn new() -> Self {
        let mut km = Self {
            normal: HashMap::new(),
            insert: HashMap::new(),
            command: HashMap::new(),
            visual: HashMap::new(),
            search: HashMap::new(),
        };
        km.load_defaults();
        km
    }

    fn load_defaults(&mut self) {
        // --- NORMAL MODE ---
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('i')), Command::SwitchMode(Mode::Insert));
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char(':')), Command::SwitchMode(Mode::Command));
        
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('h')), Command::MoveLeft);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Left), Command::MoveLeft);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('j')), Command::MoveDown);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Down), Command::MoveDown);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('k')), Command::MoveUp);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Up), Command::MoveUp);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('l')), Command::MoveRight);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Right), Command::MoveRight);
        
        self.normal.insert(KeyCombo::unmodified(KeyCode::Home), Command::MoveToLineStart);
        self.normal.insert(KeyCombo::unmodified(KeyCode::End), Command::MoveToLineEnd);
        
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('u')), Command::Undo);
        self.normal.insert(KeyCombo::with_ctrl(KeyCode::Char('r')), Command::Redo);
        
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('x')), Command::DeleteForward);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Delete), Command::DeleteForward);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('v')), Command::SwitchMode(Mode::Visual));
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('p')), Command::Paste);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('/')), Command::SwitchMode(Mode::Search));
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('o')), Command::OpenLineBelow);
        self.normal.insert(KeyCombo::with_shift(KeyCode::Char('O')), Command::OpenLineAbove);
        self.normal.insert(KeyCombo::with_shift(KeyCode::Char('J')), Command::JoinLines);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('~')), Command::ToggleCase);

        // 'g' primes the jump sequence
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('g')), Command::PrepareJumpG);
        
        // 'G' (Shift+g) jumps straight to the end
        self.normal.insert(KeyCombo::with_shift(KeyCode::Char('G')), Command::MoveToBufferEnd);

        // --- INSERT MODE ---
        // (Note: Standard typing is handled dynamically in the Editor, these are explicit overrides)
        self.insert.insert(KeyCombo::unmodified(KeyCode::Esc), Command::SwitchMode(Mode::Normal));
        self.insert.insert(KeyCombo::unmodified(KeyCode::Enter), Command::BufferChar('\n'));
        self.insert.insert(KeyCombo::unmodified(KeyCode::Backspace), Command::BufferBackspace);
            self.insert.insert(KeyCombo::unmodified(KeyCode::Enter), Command::InsertNewLine);

        // Add arrow navigation while staying in Insert mode
        self.insert.insert(KeyCombo::unmodified(KeyCode::Left), Command::MoveLeft);
        self.insert.insert(KeyCombo::unmodified(KeyCode::Right), Command::MoveRight);
        self.insert.insert(KeyCombo::unmodified(KeyCode::Up), Command::MoveUp);
        self.insert.insert(KeyCombo::unmodified(KeyCode::Down), Command::MoveDown);

        // --- COMMAND MODE ---
        self.command.insert(KeyCombo::unmodified(KeyCode::Esc), Command::SwitchMode(Mode::Normal));
        self.command.insert(KeyCombo::unmodified(KeyCode::Backspace), Command::BackspaceCommand);
        self.command.insert(KeyCombo::unmodified(KeyCode::Enter), Command::ExecuteCommand);

        // --- Word Navigation ---
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('w')), Command::MoveWordForward);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('b')), Command::MoveWordBackward);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('e')), Command::MoveWordEnd);

        // --- VISUAL MODE --- 
        self.visual.insert(KeyCombo::unmodified(KeyCode::Esc), Command::SwitchMode(Mode::Normal));    
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('y')), Command::Yank);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('p')), Command::Paste);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('h')), Command::MoveLeft);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('j')), Command::MoveDown);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('k')), Command::MoveUp);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('l')), Command::MoveRight);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('~')), Command::ToggleCase);

        // Add arrow navigation for highlighting
        self.visual.insert(KeyCombo::unmodified(KeyCode::Left), Command::MoveLeft);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Right), Command::MoveRight);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Up), Command::MoveUp);
        self.visual.insert(KeyCombo::unmodified(KeyCode::Down), Command::MoveDown);
        // Shift + . is >
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('>')), Command::ShiftRight);
        // Shift + , is <
        self.visual.insert(KeyCombo::unmodified(KeyCode::Char('<')), Command::ShiftLeft);

        // --- SEARCH MODE ---
        self.search.insert(KeyCombo::unmodified(KeyCode::Esc), Command::SwitchMode(Mode::Normal));
        self.search.insert(KeyCombo::unmodified(KeyCode::Backspace), Command::BackspaceSearch);
        self.search.insert(KeyCombo::unmodified(KeyCode::Enter), Command::ExecuteSearch);
        self.normal.insert(KeyCombo::unmodified(KeyCode::Char('n')), Command::FindNext);
        // Crossterm generally registers capital letters as Shift + the lowercase key
        self.normal.insert(KeyCombo::with_shift(KeyCode::Char('N')), Command::FindPrevious);
    }
}
