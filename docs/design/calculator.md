# Calculator

Decision record for the calculator module (`sysdeck-calc`, and later its panel). **Status: decided with the user 2026-12-23; the three steps are built: the arithmetic, the panel with the basic view, and the scientific view.** The rules in `AGENTS.md` still apply.

## Decisions

- **Own crate for the arithmetic, `sysdeck-calc`**: no D-Bus, no files, no graphics, no dependencies and no `unsafe`. The panel (PR 2) lives in the same crate, as the other small panels do, and only calls `evaluate` and `display`.
- **`f64`, shown with 12 significant digits** (`SIGNIFICANT_DIGITS`), so `0.1 + 0.2` shows `0.3`. It is not exact decimal arithmetic and does not claim to be: a calculator for a desktop panel, not for accounts. `-0` is shown as `0`. Plain digits from `1e-5` up to `1e15`, scientific (`1.5e20`) beyond.
- **History in memory only**, never written to disk (decided with the user): no files to protect, corrupt or bound.
- **The decimal mark is `.` or `,` on input and follows the language of the interface on output** (`DecimalMark`). Consequence, written down on purpose: a `,` cannot separate the arguments of a function, so **every function takes one argument** and `mod` and `^` are operators. If a two-argument function is ever added it needs a different separator (`;`) and a new decision here.
- **No implicit multiplication**: `2(3)` and `2pi` are mistakes, not products. It is the surprising part of most calculators, and it would make `2e3` (an exponent) and `2e` ambiguous.
- **No `eval`, no scripting**: a hand-written lexer and a recursive descent parser, and a tree that is evaluated; nothing else can be said in the language than what the grammar in `lib.rs` allows.

## Precedence (tested, and shown in the help of the panel)

From the loosest to the tightest: `+ -`, then `* / mod`, then the unary sign, then `^`, then the postfix `!`.

- `-2^2` is **`-4`**: the power binds tighter than the minus. `(-2)^2` is `4`.
- `2^-2` is `0.25`: the exponent may have a sign.
- `2^3^2` is `2^9 = 512`: the power groups to the right. `2^3!` is `2^6`.
- `mod` takes the sign of the divisor: `-1 mod 5` is `4`, `1 mod -5` is `-4`.

## Bounds (untrusted input, nothing is allocated before it is checked)

| What | Limit |
| --- | --- |
| Characters of an expression | 256 (`MAX_INPUT_CHARS`), counted in characters, not bytes |
| Tokens | 128 (`MAX_TOKENS`); blanks do not count |
| Nesting (parentheses, calls, signs, powers) | 32 (`MAX_DEPTH`) |
| Factorial | whole numbers from 0 to 170 (`MAX_FACTORIAL`) |
| Name in an error | 16 characters |

Every mistake is a `CalcError` and never a panic; every result is checked to be finite after each step (`NaN` is `Domain`, an infinity is `Overflow`, a zero divisor is `DivisionByZero`), so what `display` receives is always a real number. `CalcError` has no text: the panel turns each variant into a sentence of its own catalogs.

## Trigonometry

`Angle` is degrees (the default), radians or gradians. In degrees and gradians the zeros are exact (`sin(180)` is `0`, not `1.2e-16`) and `tan(90)` is a `Domain` error; radians have no exact half turn, so `sin(pi)` is the honest `1.22e-16`. The inverse functions answer in the unit of the mode.

## What the tests prove

Unit tests for each module (lexer, parser, evaluator, functions, format); an integration table of expressions; and a deterministic random test (`tests/robust.rs`, no dependencies) that feeds soup of pieces and random characters and requires a value or an error, never a panic and never a non-finite result. Mutation: `cargo mutants -p sysdeck-calc` gives 260 mutants, 0 missed (6 time out because they stop the parser from advancing, which the 4 s limit catches). Those mutants build trees without end and used 12 GB, so run them with `--timeout 4 -- -- --test-threads=2` and inside a memory limit (`systemd-run --user --scope -p MemoryMax=12G`).

## Steps

1. **Arithmetic** (built): lexer, parser, evaluator, functions, format, limits.
2. **Panel and basic view** (built 2026-12-23): see "The panel" below.
3. **Scientific view** (built 2026-12-23): see "The scientific view" below.

## The panel (PR 2, built 2026-12-23)

- **The crate is the panel and the arithmetic**: `sysdeck-calc` exposes `panel()`, one optional feature of `sysdeck` (`calc`, on by default, one line in `registry.rs`, **Calculator** after Files). The NixOS option `programs.sysdeck.modules.calc` appears by itself, because the list of modules is read from the features of `crates/sysdeck`. No D-Bus, no service, no jobs and no file: nothing leaves the process, and the history lives in memory only.
- **State and keys are apart from the screen.** `state.rs` holds the line, the history (100 at most, `history.rs`), `ans`, the angle and the decimal mark, and what each key does; `keys.rs` turns a key into an action; `draw.rs` only draws. Each is tried alone.
- **The line is text, so a letter cannot be a command.** The panel takes every key while it is in front (`captures_text`), `q` and `Esc` included. The commands are the arrows, `Enter`, `Ctrl-Y` (copy) and `Ctrl-U` (clear the line); `Alt` and the other `Ctrl` keys do nothing. **This changes what was planned** (`y` to copy): `y` is a letter of a line that is edited, and a key that is both a letter and a command cannot be told apart.
- **`Esc` clears the line and, with it empty, gives the focus back to the list of modules** (`take_focus_release`): a panel that takes every key has no other way to leave.
- **The result is calculated as it is typed** and shown below the line; half an expression has no result and no complaint. A mistake is said only on `Enter`, in the sentence of the language, with the position counted from 1, and the line stays to be mended; the next key takes the sentence away. A result goes to the history and the line is left empty; `ans` is the last result and a mistake does not change it.
- **The result of `Enter` stays in sight** (2026-12-23, the first step towards a calculator with keys to press): with the line empty, the line of the answer shows `= 14` until the next key, which takes it away (`Enter` on an empty line does not). **`=` is `Enter`**: the line has no use for the sign, so it asks for the result and is never typed. **An operator on an empty line goes on from the last result**: `+ * / ^ × ÷ !` typed there make the line start with `ans` once there is a result (`ans+`, `ans!`); `-` is left alone because it can start a number.
- **The arrows walk the history**: Up brings the calculation before the one on the line, Down the one after it and, at the end, an empty line. Typing after a recall starts the walk again.
- **Copying** (`Ctrl-Y`) puts the result of the line, or else the last one, in `take_clipboard`, which the shell gives to the clipboard of the terminal: the crate does not know the clipboard of the session and is not tied to it. What is copied is what is shown, with the decimal mark of the language.
- **The decimal mark is a key of the catalog** (`decimal_mark`: `.` in en-US, `,` in es-ES), so there is no list of languages in the code; both marks are read as input.
- **Limits at the line**: 256 characters (what the evaluator takes), and a control character is not taken.
- **The basic view** says the operators (`+ - * / ^ mod ! ( )`) and that `ans` is the last result. The functions and constants already work if typed (the arithmetic has them); what PR 3 adds is the scientific view that offers them, the angle mode and memory.

## The scientific view (PR 3, built 2026-12-23)

- **`F2` switches between the two views** (it was `Tab` until the keypad, 2026-12-23: `Tab` now goes between the line and the keys) and loses nothing: the line, the history and the memory stay. The view is not kept between sessions.
- **What the view adds is shown, not what the arithmetic can do**: the functions and constants were always accepted when typed. The scientific view lists them (`sin cos tan asin acos atan ln log exp sqrt cbrt abs`, `pi e ans mem`), says the unit of the angles and what the memory holds, and shows the result in hexadecimal, binary and octal.
- **The unit of the angles** (`Ctrl-T`: degrees, radians, gradians, in that order) also works in the basic view, because it changes what `sin(90)` gives and a person who typed it there must be able to change it.
- **The keys of the scientific view, as pure pieces (2026-12-23, not drawn yet; decided with the owner).** `keypad::SCIENCE` is a block of 4 rows by 5 columns with only what the engine has: the functions `sin cos tan asin acos atan ln log exp sqrt cbrt abs` (each types its name and the parenthesis it opens, the closing one is typed), the constants `π` (types `pi`), `e` and `mem`, and the keys of state `DEG` (changes the unit of the angles; its label will tell the unit), `M+`, `M−`, `MC` and `Sci` (the view), the same as `Ctrl-T`, `Ctrl-P`, `Ctrl-N`, `Ctrl-K` and `F2`. There is no `%`, `x²` or `1/x`. Functions have the color of the signs (`accent`), and the keys of state `muted` over `surface`. `Arrangement` says where the blocks are: `Basic` (the basic one alone), `Wide` (the scientific one on the left, the rows side by side, from **60 columns**, two blocks of the least width) and `Stacked` (the scientific one over the basic one, from **13 lines**, 21 with a free line between the rows); a key is its index in the order basic then scientific (44), and its cells in the grid depend on the arrangement (`Arrangement::cell`). In the scientific view `layout(width, height, view)` takes the first that fits, and if neither does the keypad is the basic one, as in the basic view. The arrows move over the cells of the grid that was drawn (`step`): across the two blocks, never off the grid, and where the cell next to it has no key (the scientific block has four rows, the basic one five) the selection stays. The last line of the display is a click (`Hit::View`) that will change the view, in either view, once it is told on the screen. **Nothing of this is drawn yet and the view is not passed to `layout` by the panel yet** (next step); the basic view looks and works as before.
- **The mouse (2026-12-23).** The panel `wants_mouse`; the shell sends it the events that are not on the list of modules or the help line, in screen coordinates, and `Ui` keeps the area of the last drawing, so a place of the screen is turned into one of the layout (`Ui::hit`, `Layout::hit`: the same function that placed what was drawn). A left click on a key presses it, makes it the selected one and lights it (the zone, line or keys, stays as it was); a click on the line of the answer copies it, as `Ctrl-Y` does; the wheel walks the history as Up and Down do on the line. Any other button or event, a click outside the area, between the rows, on the display's other lines, before the first drawing, or where there are no keys, does nothing. The key that was lit goes out with the next event, of the keyboard or the mouse.
- **The keypad is drawn and pressed with the keyboard (2026-12-23).** `draw::draw` asks `layout` for the size: with room it draws the display (four lines: the last calculation on the right, the line on the left, what it gives on the right, and in the scientific view the status and the bases) over the keys, coloured by what they are (`surface` background; digits `text`, signs `accent`, `C` and `⌫` `warn`, `=` inverted on `accent`); without room it is the text view as it always was. `Tab` goes from the line to the keys and back (with no keys drawn it does nothing); while the keys have the arrows, Up/Down/Left/Right move the selection (inverted on `accent`), `Enter` and `Space` press the selected key (so `Enter` does not calculate: the `=` key does), and `Esc` gives the line back without clearing it. Anything else, typing included, is for the line at any time, and the key that says it is lit. A pressed key stays lit (`good`) until the next key: there is no clock to put it out. The scientific functions are still the text line under the keys; their keys come in a later step. What the screen keeps (zone, selection, lit key) is `ui.rs`, apart from the calculator.
- **The keypad of the basic view, as pure pieces (2026-12-23).** Decided with the owner: a display over a grid of keys like the one of GNOME Calculator, which the arrows and the mouse can press; the line stays typed at any time. `keypad.rs` is the table of the 24 keys of a grid of 5 columns by 5 rows (`=` takes two columns; the symbols are not translated): what a key is drawn as, what it types (`÷` types `/`, `mod` types ` mod ` so that two words never join) or which action it asks, and its kind, for the color. `keypad/select.rs` moves the selection with the arrows: to the neighbour of the left column of the key, never off the grid and never wrapping. `layout.rs` is the one function that says where the display and each key go for an area of a given size, and which key a click is (`Layout::key_at`), so that what is drawn and what is clicked are the same places: less than 30 columns or 9 lines there are no keys (`Tier::Text`, the display has it all); from 9 lines the rows are one under the other, from 13 a free line apart; a key is as wide as the area allows between 6 and 9 cells and the keypad is centered. The scientific block, the column of the history and the drawing come in later steps; the modules are marked `expect(dead_code)` until the panel uses them.
- **The memory is a number that `mem` reads, as `ans` reads the last result**; there is no key that types it. `Ctrl-P` adds the result of the line (or, with no result, the last one) to the memory, `Ctrl-N` takes it away, `Ctrl-K` forgets it. This replaces the plan's `M+ M- MR MC`: with the line as text, `MR` is just typing `mem`, which is what makes it usable inside an expression (`mem*2`). A memory that would not fit in an `f64` is a mistake (`Overflow`) and stays as it was. **The memory is not saved**, like the history.
- **The bases** are told for a whole number that an `f64` holds exactly (at most 2^53), with the sign before the prefix (`-0xFF`); a fraction, or a number that is bigger, leaves the line empty so that the lines below do not jump. With an empty line they are those of the last result.
- **`mem` is a name of the language** (`Env::memory`), so the grammar says `primary = number | "pi" | "e" | "ans" | "mem" | ...`.
- **Keys that are commands now**: `F2`, `Ctrl-T`, `Ctrl-P`, `Ctrl-N`, `Ctrl-K`, besides those of the basic view. A terminal may use `Ctrl-P` and `Ctrl-N` for itself (a multiplexer), in which case the key does not arrive.
