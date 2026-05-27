// src/command.rs
/// Strand editor input modes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    Command,
    Visual,
    Search,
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
    MoveToBufferStart,
    MoveToBufferEnd,

    // --- Semantic Navigation ---
    MoveWordForward,  // w
    MoveWordBackward, // b
    MoveWordEnd,      // e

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
    ToggleCase,
    ShiftRight,
    ShiftLeft,

    // --- Modal State & Command Bar ---
    SwitchMode(Mode),
    AppendCommand(char),
    BackspaceCommand,
    ExecuteCommand,
    OpenLineAbove,
    OpenLineBelow,
    JoinLines,
    InsertNewLine,

    // --- 'gg' primer ---
    PrepareJumpG,

    // --- Search Bar ---
    AppendSearch(char),
    BackspaceSearch,
    ExecuteSearch,
    FindNext,
    FindPrevious,
}
