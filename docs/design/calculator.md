# Calculator

Decision record for the calculator module (`sysdeck-calc`, and later its panel). **Status: decided with the user 2026-12-23; PR 1 built (the arithmetic, no screen); the panel (PR 2) and the scientific view (PR 3) are not built.** The rules in `AGENTS.md` still apply.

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
2. **Panel and basic view**: state, keys, drawing, i18n (en-US and es-ES), registration (workspace dependency, feature `calc`, one line in `registry.rs`, the option in the NixOS module). `y` copies the result only if the panel API offers the session clipboard without tying the crate to the shell; otherwise the key is left out.
3. **Scientific view**: `Tab` switches, the functions and constants, the angle mode, memory (`M+ M- MR MC`) and the result in hex, binary and octal for whole numbers.
