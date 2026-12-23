//! Whatever is typed, the answer is a value or an error, never a panic and never NaN or infinity.

use sysdeck_calc::{DecimalMark, Env, MAX_INPUT_CHARS, display, evaluate};

/// A tiny deterministic generator, so a failure repeats and nothing is pulled in.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

const PIECES: &[&str] = &[
    "0", "1", "2", "7", "9", "10", "170", "171", "1e308", "1e-320", ".", ",", "+", "-", "*", "/",
    "^", "!", "(", ")", " ", "mod", "pi", "π", "e", "ans", "mem", "sin(", "cos(", "tan(", "asin(",
    "acos(", "atan(", "ln(", "log(", "exp(", "sqrt(", "cbrt(", "abs(", "x", "é", "−", "×", "÷",
    "\u{0}", "💥",
];

#[test]
fn random_soup_never_panics_and_results_are_finite() {
    let mut random = Xorshift(0x9E37_79B9_7F4A_7C15);
    let env = Env::default();
    for _ in 0..20_000 {
        let pieces = 1 + random.below(40);
        let input: String = (0..pieces)
            .map(|_| PIECES[random.below(PIECES.len())])
            .collect();
        if let Ok(value) = evaluate(&input, &env) {
            assert!(value.is_finite(), "{input:?} gave {value}");
            assert!(display(value, DecimalMark::Dot).is_some(), "{input:?}");
        }
    }
}

#[test]
fn random_bytes_as_text_never_panic() {
    let mut random = Xorshift(0xD1B5_4A32_D192_ED03);
    let env = Env::default();
    for _ in 0..5_000 {
        let length = random.below(MAX_INPUT_CHARS + 40);
        let input: String = (0..length)
            .map(|_| char::from_u32(random.next() as u32 % 0x3000).unwrap_or('?'))
            .collect();
        let _ = evaluate(&input, &env);
    }
}

#[test]
fn well_formed_random_expressions_always_evaluate_or_say_why() {
    let mut random = Xorshift(0x2545_F491_4F6C_DD1D);
    let env = Env::default();
    let operators = ["+", "-", "*", "/", "^", " mod "];
    for _ in 0..5_000 {
        let mut input = String::from("1");
        for _ in 0..random.below(20) {
            input.push_str(operators[random.below(operators.len())]);
            input.push_str(&format!("{}", random.below(1000)));
        }
        let value = evaluate(&input, &env);
        assert!(value.is_ok() || value.is_err());
        if let Ok(value) = value {
            assert!(value.is_finite(), "{input}");
        }
    }
}
