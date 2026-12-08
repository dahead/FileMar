//! gettext plural rules: the `Plural-Forms` header (`nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 ? 1 : 2);`)
//! parsed once into the steps of its expression and evaluated per count. The expression is C: `?:`, `||`, `&&`,
//! comparisons, `+ - * / %`, `!`, parentheses, `n` and integer literals; a comparison is 1 or 0.

use std::borrow::Cow;
use std::fmt;

/// Why a `Plural-Forms` header does not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluralRuleError {
    /// `nplurals` is no number.
    BadCount,
    /// `nplurals` is not 1 to 6.
    CountOutOfRange(usize),
    /// `nplurals` or `plural` is missing.
    Incomplete,
    MissingColon,
    MissingParenthesis,
    /// The expression cannot go on at this byte.
    UnexpectedAt(usize),
    /// Text after the end of the expression.
    TrailingText(String),
}

impl fmt::Display for PluralRuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PluralRuleError::BadCount => f.write_str("bad nplurals"),
            PluralRuleError::CountOutOfRange(count) => write!(f, "nplurals must be 1 to 6, not {count}"),
            PluralRuleError::Incomplete => f.write_str("Plural-Forms needs nplurals and plural"),
            PluralRuleError::MissingColon => f.write_str("missing : in the plural rule"),
            PluralRuleError::MissingParenthesis => f.write_str("missing ) in the plural rule"),
            PluralRuleError::UnexpectedAt(at) => write!(f, "unexpected text in the plural rule at {at}"),
            PluralRuleError::TrailingText(text) => write!(f, "unexpected text in the plural rule: {text}"),
        }
    }
}

impl std::error::Error for PluralRuleError {}

/// The plural rule of a language: the number of forms and the expression that picks one, as steps in postfix order
/// (operands first, then what joins them), so a rule can be a constant built into the binary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluralRule {
    count: usize,
    steps: Cow<'static, [Step]>,
}

/// One step of a rule's expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The count the form is picked for.
    N,
    Num(u64),
    /// Negates the value before it.
    Not,
    /// Joins the two values before it.
    Binary(Op),
    /// `c ? a : b` of the three values before it.
    Choice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl Op {
    /// `a op b` as C counts it: a comparison is 1 or 0, a division by zero 0.
    fn apply(self, a: u64, b: u64) -> u64 {
        match self {
            Op::Or => u64::from(a != 0 || b != 0),
            Op::And => u64::from(a != 0 && b != 0),
            Op::Eq => u64::from(a == b),
            Op::Ne => u64::from(a != b),
            Op::Lt => u64::from(a < b),
            Op::Le => u64::from(a <= b),
            Op::Gt => u64::from(a > b),
            Op::Ge => u64::from(a >= b),
            Op::Add => a.wrapping_add(b),
            Op::Sub => a.wrapping_sub(b),
            Op::Mul => a.wrapping_mul(b),
            Op::Div => a.checked_div(b).unwrap_or(0),
            Op::Rem => a.checked_rem(b).unwrap_or(0),
        }
    }
}

/// Binary operators by precedence, loosest first.
const LEVELS: &[&[(&str, Op)]] = &[
    &[("||", Op::Or)],
    &[("&&", Op::And)],
    &[("==", Op::Eq), ("!=", Op::Ne)],
    &[("<=", Op::Le), (">=", Op::Ge), ("<", Op::Lt), (">", Op::Gt)],
    &[("+", Op::Add), ("-", Op::Sub)],
    &[("*", Op::Mul), ("/", Op::Div), ("%", Op::Rem)],
];

impl PluralRule {
    /// A rule from its parts, for the tables the build script writes (it checked them by parsing the header).
    pub(crate) const fn built(count: usize, steps: &'static [Step]) -> PluralRule {
        PluralRule { count, steps: Cow::Borrowed(steps) }
    }

    /// The rule as the Rust expression that builds it with [`PluralRule::built`].
    #[allow(dead_code, reason = "only the build script, which includes this module by path, writes rules as source")]
    pub(crate) fn source(&self) -> String {
        let steps: Vec<String> = self
            .steps
            .iter()
            .map(|step| match step {
                Step::Binary(op) => format!("crate::plural::Step::Binary(crate::plural::Op::{op:?})"),
                Step::N | Step::Num(_) | Step::Not | Step::Choice => format!("crate::plural::Step::{step:?}"),
            })
            .collect();
        format!("PluralRule::built({}, &[{}])", self.count, steps.join(", "))
    }

    /// Parses a `Plural-Forms` header value.
    pub fn parse(header: &str) -> Result<PluralRule, PluralRuleError> {
        let mut count = None;
        let mut steps = None;
        for part in header.split(';') {
            let Some((key, value)) = part.split_once('=') else { continue };
            match key.trim() {
                "nplurals" => count = Some(value.trim().parse::<usize>().map_err(|_| PluralRuleError::BadCount)?),
                "plural" => {
                    let mut p = ExprParser { s: value.as_bytes(), at: 0, out: Vec::new() };
                    p.choice()?;
                    p.skip_space();
                    if p.at != p.s.len() {
                        return Err(PluralRuleError::TrailingText(value[p.at..].to_owned()));
                    }
                    steps = Some(p.out);
                }
                _ => {}
            }
        }
        match (count, steps) {
            (Some(count), Some(steps)) if (1..=6).contains(&count) => {
                Ok(PluralRule { count, steps: Cow::Owned(steps) })
            }
            (Some(count), Some(_)) => Err(PluralRuleError::CountOutOfRange(count)),
            _ => Err(PluralRuleError::Incomplete),
        }
    }

    /// Number of plural forms.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The plural form for count `n` (always below [`PluralRule::count`]).
    pub fn index(&self, n: u64) -> usize {
        usize::try_from(eval(&self.steps, n).0).unwrap_or(0).min(self.count - 1)
    }
}

/// The value of the expression `steps` ends with, for count `n`, and the steps before that expression.
fn eval(steps: &[Step], n: u64) -> (u64, &[Step]) {
    let Some((last, rest)) = steps.split_last() else { return (0, steps) };
    match *last {
        Step::N => (n, rest),
        Step::Num(v) => (v, rest),
        Step::Not => {
            let (a, rest) = eval(rest, n);
            (u64::from(a == 0), rest)
        }
        Step::Binary(op) => {
            let (b, rest) = eval(rest, n);
            let (a, rest) = eval(rest, n);
            (op.apply(a, b), rest)
        }
        Step::Choice => {
            let (no, rest) = eval(rest, n);
            let (yes, rest) = eval(rest, n);
            let (cond, rest) = eval(rest, n);
            (if cond != 0 { yes } else { no }, rest)
        }
    }
}

/// Reads the expression and writes its steps to `out`.
struct ExprParser<'a> {
    s: &'a [u8],
    at: usize,
    out: Vec<Step>,
}

impl ExprParser<'_> {
    fn skip_space(&mut self) {
        while self.s.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip_space();
        let found = self.s[self.at..].starts_with(token.as_bytes());
        // "!" must not take the first half of "!=", "<" not of "<=".
        let split = matches!(token, "!" | "<" | ">") && self.s.get(self.at + 1) == Some(&b'=');
        if found && !split {
            self.at += token.len();
        }
        found && !split
    }

    fn choice(&mut self) -> Result<(), PluralRuleError> {
        self.binary(0)?;
        if !self.eat("?") {
            return Ok(());
        }
        self.choice()?;
        if !self.eat(":") {
            return Err(PluralRuleError::MissingColon);
        }
        self.choice()?;
        self.out.push(Step::Choice);
        Ok(())
    }

    fn binary(&mut self, level: usize) -> Result<(), PluralRuleError> {
        let Some(ops) = LEVELS.get(level) else { return self.unary() };
        self.binary(level + 1)?;
        while let Some(&(_, op)) = ops.iter().find(|(token, _)| self.eat(token)) {
            self.binary(level + 1)?;
            self.out.push(Step::Binary(op));
        }
        Ok(())
    }

    fn unary(&mut self) -> Result<(), PluralRuleError> {
        if self.eat("!") {
            self.unary()?;
            self.out.push(Step::Not);
            return Ok(());
        }
        if self.eat("(") {
            self.choice()?;
            return if self.eat(")") { Ok(()) } else { Err(PluralRuleError::MissingParenthesis) };
        }
        if self.eat("n") {
            self.out.push(Step::N);
            return Ok(());
        }
        let start = self.at;
        while self.s.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        let number = std::str::from_utf8(&self.s[start..self.at]).ok().and_then(|digits| digits.parse().ok());
        self.out.push(Step::Num(number.ok_or(PluralRuleError::UnexpectedAt(start))?));
        Ok(())
    }
}
