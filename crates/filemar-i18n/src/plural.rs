//! gettext plural rules: the `Plural-Forms` header (`nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 ? 1 : 2);`)
//! parsed once into a small expression tree and evaluated per count. The expression is C: `?:`, `||`, `&&`,
//! comparisons, `+ - * / %`, `!`, parentheses, `n` and integer literals; a comparison is 1 or 0.

/// The plural rule of a language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluralRule {
    count: usize,
    expr: Expr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Expr {
    N,
    Num(u64),
    Not(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Choice(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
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
    /// English and every language with one singular form: `n != 1`.
    pub fn english() -> PluralRule {
        PluralRule { count: 2, expr: Expr::Binary(Op::Ne, Box::new(Expr::N), Box::new(Expr::Num(1))) }
    }

    /// Parses a `Plural-Forms` header value.
    pub fn parse(header: &str) -> Result<PluralRule, String> {
        let mut count = None;
        let mut expr = None;
        for part in header.split(';') {
            let Some((key, value)) = part.split_once('=') else { continue };
            match key.trim() {
                "nplurals" => count = Some(value.trim().parse::<usize>().map_err(|_| "bad nplurals".to_owned())?),
                "plural" => {
                    let mut p = ExprParser { s: value.as_bytes(), at: 0 };
                    let e = p.choice()?;
                    p.skip_space();
                    if p.at != p.s.len() {
                        return Err(format!("unexpected text in the plural rule: {}", &value[p.at..]));
                    }
                    expr = Some(e);
                }
                _ => {}
            }
        }
        match (count, expr) {
            (Some(count), Some(expr)) if (1..=6).contains(&count) => Ok(PluralRule { count, expr }),
            (Some(_), Some(_)) => Err("nplurals must be 1 to 6".to_owned()),
            _ => Err("Plural-Forms needs nplurals and plural".to_owned()),
        }
    }

    /// Number of plural forms.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The plural form for count `n` (always below [`PluralRule::count`]).
    pub fn index(&self, n: u64) -> usize {
        usize::try_from(eval(&self.expr, n)).unwrap_or(0).min(self.count - 1)
    }
}

fn eval(e: &Expr, n: u64) -> u64 {
    match e {
        Expr::N => n,
        Expr::Num(v) => *v,
        Expr::Not(a) => u64::from(eval(a, n) == 0),
        Expr::Choice(c, a, b) => {
            if eval(c, n) != 0 {
                eval(a, n)
            } else {
                eval(b, n)
            }
        }
        Expr::Binary(op, a, b) => {
            let a = eval(a, n);
            // `||` and `&&` need both sides only when the first does not decide.
            match op {
                Op::Or => return u64::from(a != 0 || eval(b, n) != 0),
                Op::And => return u64::from(a != 0 && eval(b, n) != 0),
                _ => {}
            }
            let b = eval(b, n);
            match op {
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
                Op::Or | Op::And => unreachable!("handled above"),
            }
        }
    }
}

struct ExprParser<'a> {
    s: &'a [u8],
    at: usize,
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

    fn choice(&mut self) -> Result<Expr, String> {
        let cond = self.binary(0)?;
        if !self.eat("?") {
            return Ok(cond);
        }
        let yes = self.choice()?;
        if !self.eat(":") {
            return Err("missing : in the plural rule".to_owned());
        }
        let no = self.choice()?;
        Ok(Expr::Choice(Box::new(cond), Box::new(yes), Box::new(no)))
    }

    fn binary(&mut self, level: usize) -> Result<Expr, String> {
        let Some(ops) = LEVELS.get(level) else { return self.unary() };
        let mut left = self.binary(level + 1)?;
        while let Some(&(_, op)) = ops.iter().find(|(token, _)| self.eat(token)) {
            let right = self.binary(level + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat("!") {
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        if self.eat("(") {
            let e = self.choice()?;
            return if self.eat(")") { Ok(e) } else { Err("missing ) in the plural rule".to_owned()) };
        }
        if self.eat("n") {
            return Ok(Expr::N);
        }
        let start = self.at;
        while self.s.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        std::str::from_utf8(&self.s[start..self.at])
            .ok()
            .and_then(|digits| digits.parse().ok())
            .map(Expr::Num)
            .ok_or_else(|| format!("unexpected text in the plural rule at {}", start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms(rule: &str, counts: &[u64]) -> Vec<usize> {
        let rule = PluralRule::parse(rule).unwrap();
        counts.iter().map(|&n| rule.index(n)).collect()
    }

    #[test]
    fn english_and_german_have_one_singular() {
        assert_eq!(forms("nplurals=2; plural=(n != 1);", &[0, 1, 2]), [1, 0, 1]);
        assert_eq!(PluralRule::english().index(1), 0);
    }

    #[test]
    fn french_counts_zero_as_singular() {
        assert_eq!(forms("nplurals=2; plural=(n > 1);", &[0, 1, 2]), [0, 0, 1]);
    }

    #[test]
    fn chinese_has_one_form() {
        assert_eq!(forms("nplurals=1; plural=0;", &[0, 1, 5]), [0, 0, 0]);
    }

    #[test]
    fn polish_has_three_forms() {
        let rule = "nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);";
        assert_eq!(forms(rule, &[1, 2, 4, 5, 12, 22, 25]), [0, 1, 1, 2, 2, 1, 2]);
    }

    #[test]
    fn negation_and_bad_rules() {
        assert_eq!(forms("nplurals=2; plural=!(n == 1);", &[1, 3]), [0, 1]);
        assert!(PluralRule::parse("nplurals=2; plural=n !! 1;").is_err());
        assert!(PluralRule::parse("nplurals=2;").is_err());
        assert!(PluralRule::parse("nplurals=9; plural=n;").is_err());
    }

    #[test]
    fn index_stays_below_the_count() {
        assert_eq!(forms("nplurals=2; plural=n;", &[7]), [1]);
    }
}
