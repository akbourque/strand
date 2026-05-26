// src/command.rs
/// Strand editor input modes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    Command,
    Visual,
}

/// Abstract user intentions. Any frontend (Crossterm, GDI, GTK, web) 
/// will translate its keyboard/mouse events into these uniform variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    // --- Editing ---
    InsertText(String),
    DeleteBackwards,
    DeleteForward,
    DeleteRange { start: usize, end: usize },

    // --- Navigation (Cursor Moves) ---
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    MoveToLineStart,
    MoveToLineEnd,

    // --- History ---
    Undo,
    Redo,

    // --- Modal Insert Buffering ---
    BufferChar(char),
    BufferBackspace,
    CommitInsertBuffer,

    // --- Registers and Clipboard ---
    Yank,
    Paste,

    // --- Modal State & Command Bar ---
    SwitchMode(Mode),
    AppendCommand(char),
    BackspaceCommand,
    ExecuteCommand,
}
