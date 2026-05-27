# Strand 🧵

**A lightweight, educational modal text editor built from scratch in safe Rust.**

Strand is not intended to replace Neovim, VS Code, or Helix. It is a minimalist, dependency-light (relying strictly on `crossterm` for the terminal interface) exploration of how modern text editors function under the hood. 

If you have ever wanted to understand the data structures and state-machine design patterns required to build a flicker-free, highly concurrent terminal text editor, the Strand source code is built to be read.

> ⚠️ **DISCLAIMER: EDUCATIONAL SOFTWARE** > Strand was built as an architectural learning project. While it features undo history and background buffer stashing, it is **not** battle-tested for production environments. Use it at your own risk. The maintainers are not responsible for lost data, corrupted files, or mangled source code. Please do not use Strand to edit your only copy of a critical file.

---

## 🏗️ Core Architecture & Design Patterns

The primary value of Strand is its internal architecture. It solves several classic text-editor engineering problems using clean, safe Rust.

### 1. The B-Tree Rope
Naive text editors use simple arrays or strings to hold text, resulting in massive performance penalties when inserting characters at the top of a large file. Strand implements a B-Tree Rope to ensure memory-efficient, lightning-fast text insertions and deletions regardless of file size.

### 2. O(1) Command Routing
Instead of relying on deeply nested, fragile `match` statements to handle user input, Strand utilizes an O(1) Dispatch Table. Raw `crossterm` key events are mathematically mapped directly to execution function pointers via a Hash Map registry. The engine does zero "thinking" when you type; it just looks up the route and fires.

### 3. The "Illusion" Buffer
To maintain a 60fps, flicker-free terminal UI during rapid typing, Strand decouples the visual rendering state from the backend data commits. Text typed in Insert mode lives in a lightweight, uncommitted string buffer that the UI splices onto the screen in real-time, only flushing to the B-Tree when a structural edit or mode change occurs.

### 4. Reverse Iteration Engines
Operations that modify multiple lines (like block shifting `>>` or Global Find & Replace `:%s`) are notoriously difficult because editing a top line scrambles the byte indices of the text below it. Strand bypasses this by iterating through matches from the bottom of the document to the top (and right to left), keeping mathematical byte offsets perfectly stable during mass mutations.

### 5. Flat-Stash Buffer Ring
Strand allows you to jump between files without forcing you to save your work first. Unsaved buffers, along with their exact cursor coordinates and complete undo stacks, are parked in a background flat-stash queue and instantly swapped back into the active arena when requested.

---

## ✨ Features

Despite being a minimalist educational project, Strand implements a robust set of power-tools:

* **Strict Modal Interface:** Normal, Insert, Visual, Command, and Search modes.
* **Dynamic Cursor Styling:** Mode-aware cursor shapes (Block, Bar, Underscore) that integrate natively with modern terminal emulators.
* **Undo Coalescing:** Groups rapid keystrokes into single, logical Undo/Redo blocks.
* **Semantic Navigation:** Vim-style word jumping (`w`, `b`, `e`) that understands code syntax boundaries.
* **Visual Block Manipulation:** Highlight text to shift indentation (`>>`, `<<`) or toggle case (`~`).
* **Named Registers:** Isolated yanking and pasting to specific clipboards (`"a` through `"z`).
* **Global Find & Replace:** Regex-free, high-performance literal string replacement (`:%s/target/replacement/g`).

---

## 🚀 Building and Running

Strand requires a standard Rust toolchain.

```bash
# Clone the repository
git clone [https://github.com/yourusername/strand.git](https://github.com/yourusername/strand.git)
cd strand

# Build the release binary
cargo build --release

# Open a file in Strand
./target/release/strand src/main.rs
```

# Open a file in Strand
```bash
./target/release/strand src/main.rs
```
## ⌨️ Keybindings & Supported Commands

Strand maps raw keystrokes directly to its internal routing engine. It supports a focused subset of standard Vim commands, designed specifically for rapid code editing.

### Modes & Transitions
| Key | Action |
| :--- | :--- |
| `i` | Enter Insert Mode |
| `v` | Enter Visual Mode |
| `:` | Enter Command Mode (Ex commands) |
| `/` | Enter Search Mode |
| `Esc` | Return to Normal Mode (flushes uncommitted buffer changes) |

### Navigation (Normal Mode)
| Key | Action |
| :--- | :--- |
| `h`, `j`, `k`, `l` | Move Left, Down, Up, Right |
| `w` | Jump forward to the start of the next semantic word |
| `b` | Jump backward to the start of the previous semantic word |
| `e` | Jump forward to the end of the current semantic word |
| `0` | Move to start of line |
| `$` | Move to end of line |
| `gg` | Jump to the very top of the buffer |
| `G` | Jump to the very bottom of the buffer |

### Editing Ergonomics (Normal Mode)
| Key | Action |
| :--- | :--- |
| `o` | Open a new line *below* the cursor and enter Insert Mode |
| `O` | Open a new line *above* the cursor and enter Insert Mode |
| `J` | Join the line below to the current line |
| `~` | Toggle character case and advance cursor |
| `p` | Paste the contents of the active register |

### Visual Mode Selections
| Key | Action |
| :--- | :--- |
| `y` | Yank (copy) the highlighted text |
| `~` | Toggle the case of the entire highlighted block |
| `>` | Shift the highlighted block right (injects 4 leading spaces) |
| `<` | Shift the highlighted block left (removes up to 4 leading spaces) |

### Registers & Clipboards
Strand supports standard isolated clipboards to prevent overwriting your yanked text.

| Sequence | Action |
| :--- | :--- |
| `"ay` | Yank text into register `a` |
| `"ap` | Paste text from register `a` |
| `"*y` | (Available for all alphabetical characters `a` through `z`) |

### Ex Commands (Command Mode)
| Command | Action |
| :--- | :--- |
| `:e <filepath>` | Open a file (parks the current buffer in the background stash) |
| `:b <id>` | Jump to a stashed background buffer by its ID |
| `:q` | Quit Strand (safely scans background queue for unsaved work) |
| `:s/old/new/g` | Find and replace on the *current line* (the `/g` flag is optional) |
| `:%s/old/new/g`| Global find and replace across the *entire buffer* |
| `:version`| Show Strand version in message bar |

*(Note: In Insert mode, pressing `Enter` automatically inherits the leading indentation of the previous line.)*  

## Forking & Contributing
Strand is a foundation. It handles the terrifying core mechanics—the UI loop, the rope, the buffer state, and the router.

If you want to take this raw engine and hook up Tree-sitter for AST syntax highlighting, wire in a Language Server Protocol (LSP) client, or build a compacting memory allocator for the background buffers, fork it and build the custom editor of your dreams!  

## Acknowledgments
This work could not have been completed without the help of Google Gemini, serving as an interactive systems engineering co-pilot during the core design, memory profiling, and architectural structuring phases.

## License
This project is licensed under the MIT License - see the LICENSE file for details.
