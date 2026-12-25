use super::Intent;
use super::numbers::word_number;
use super::text::{fold, is_devanagari};

const MAX_TEXT: usize = 240;
const MAX_ITEMS: usize = 64;
const MAX_DIGITS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Ratio {
    n: i128,
    d: i128,
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs().max(1)
}

impl Ratio {
    const HUNDRED: Ratio = Ratio { n: 100, d: 1 };

    fn new(n: i128, d: i128) -> Option<Self> {
        if d == 0 || n == i128::MIN || d == i128::MIN {
            return None;
        }
        let g = gcd(n, d) * if d < 0 { -1 } else { 1 };
        Some(Self { n: n / g, d: d / g })
    }
    fn whole(n: i64) -> Self {
        Self { n: i128::from(n), d: 1 }
    }
    fn add(self, o: Self) -> Option<Self> {
        let n = self.n.checked_mul(o.d)?.checked_add(o.n.checked_mul(self.d)?)?;
        Self::new(n, self.d.checked_mul(o.d)?)
    }
    fn neg(self) -> Self {
        Self { n: -self.n, d: self.d }
    }
    fn mul(self, o: Self) -> Option<Self> {
        Self::new(self.n.checked_mul(o.n)?, self.d.checked_mul(o.d)?)
    }
    fn div(self, o: Self) -> Option<Self> {
        Self::new(self.n.checked_mul(o.d)?, self.d.checked_mul(o.n)?)
    }
    fn pow(self, o: Self) -> Option<Self> {
        if o.d != 1 || !(0..=64).contains(&o.n) || self.n == 0 && o.n == 0 {
            return None;
        }
        let e = u32::try_from(o.n).ok()?;
        Self::new(self.n.checked_pow(e)?, self.d.checked_pow(e)?)
    }
    fn parse(s: &str) -> Option<Self> {
        let (whole, part) = s.split_once('.').unwrap_or((s, ""));
        if whole.len() + part.len() > MAX_DIGITS {
            return None;
        }
        let n: i128 = format!("{whole}{part}").parse().ok()?;
        Self::new(n, 10i128.checked_pow(u32::try_from(part.len()).ok()?)?)
    }

    fn show(self) -> Option<String> {
        let (n, d) = (self.n.unsigned_abs(), self.d.unsigned_abs());
        let mut rest = d;
        for p in [2, 5] {
            while rest % p == 0 {
                rest /= p;
            }
        }
        let exact_places = if rest == 1 { (0..=12u32).find(|p| 10u128.pow(*p) % d == 0) } else { None };
        let mut places = 6;
        if exact_places.is_none() && n < d {
            let mut scaled = n;
            while scaled.checked_mul(10)? < d {
                scaled *= 10;
                places += 1;
                if places > 18 {
                    return None;
                }
            }
        }
        let places = exact_places.unwrap_or(places);
        let scale = 10u128.pow(places);
        let digits = n.checked_mul(scale)?.checked_add(d / 2)? / d;
        let (int, frac) = (digits / scale, digits % scale);
        let sign = if self.n < 0 && digits != 0 { "-" } else { "" };
        let frac = if places == 0 { String::new() } else { format!("{frac:0width$}", width = places as usize) };
        let frac = frac.trim_end_matches('0');
        Some(if frac.is_empty() { format!("{sign}{int}") } else { format!("{sign}{int}.{frac}") })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Verb {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Item {
    Num { v: Ratio, spoken: bool, padded: bool },
    Scale(i64),
    Op { c: char, spaced: bool, spoken: bool },
    Percent,
    Left,
    Right,
    Of,
    And,
    From,
    Inside,
    Ko,
    By,
    Do,
    Verb(Verb),
    Ask { strong: bool },
}

fn word(raw: &str) -> Option<Option<Item>> {
    let key = fold(raw);
    let t = super::text::Token { start: 0, end: raw.len(), key };
    let t = Some(&t);
    Some(Some(if is!(t, "plus plas") {
        Item::Op { c: '+', spaced: true, spoken: true }
    } else if is!(t, "minus mainas") {
        Item::Op { c: '-', spaced: true, spoken: true }
    } else if is!(t, "into times intu") {
        Item::Op { c: '*', spaced: true, spoken: true }
    } else if is!(t, "multiply multiplied guna maltiplai") {
        Item::Verb(Verb::Mul)
    } else if is!(t, "divide divided bhaag bhag divaid") {
        Item::Verb(Verb::Div)
    } else if is!(t, "add sum jod jodo jodkar") {
        Item::Verb(Verb::Add)
    } else if is!(t, "subtract ghatao ghata ghatake") {
        Item::Verb(Verb::Sub)
    } else if is!(t, "percent percentage pratishat parsent fisadi persent") {
        Item::Percent
    } else if is!(t, "of ka ki ke") {
        Item::Of
    } else if is!(t, "and aur to") {
        Item::And
    } else if is!(t, "from se") {
        Item::From
    } else if is!(t, "mein me main men") {
        Item::Inside
    } else if is!(t, "ko") {
        Item::Ko
    } else if is!(t, "by") {
        Item::By
    } else if is!(t, "do") {
        Item::Do
    } else if is!(t, "hundred sau") {
        Item::Scale(100)
    } else if is!(t, "thousand hazar hazaar") {
        Item::Scale(1_000)
    } else if is!(t, "lakh lac lakhs") {
        Item::Scale(100_000)
    } else if is!(t, "million") {
        Item::Scale(1_000_000)
    } else if is!(t, "crore karod crores karor") {
        Item::Scale(10_000_000)
    } else if is!(t, "billion") {
        Item::Scale(1_000_000_000)
    } else if is!(t, "kitna kitne kitni calculate kailkulet compute solve evaluate hisab equals equal much") {
        Item::Ask { strong: true }
    } else if is!(
        t,
        "what whats is kya hai hain hota hoga hote honge batao bata bataiye tell the how please jarvis answer jawab kar karo karke kijiye de dena sir bhai value"
    ) {
        Item::Ask { strong: false }
    } else if is!(t, "rs rupees rupaye rupay rupee") {
        return Some(None);
    } else {
        let v = Ratio::whole(word_number(raw, &fold(raw))?);
        Item::Num { v, spoken: true, padded: false }
    }))
}

fn lex(text: &str) -> Option<Vec<Item>> {
    let chars: Vec<char> = text
        .chars()
        .map(|c| if ('०'..='९').contains(&c) { char::from_digit(c as u32 - '०' as u32, 10).unwrap_or('0') } else { c })
        .collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or(' ');
    let letter = |c: char| c.is_alphabetic() || is_devanagari(c) && !matches!(c, '।' | '॥');
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if out.len() >= MAX_ITEMS {
            return None;
        }
        let c = chars[i];
        let before = if i == 0 { ' ' } else { at(i - 1) };
        if c.is_whitespace() || matches!(c, '₹' | '$') {
            i += 1;
        } else if c.is_ascii_digit() {
            let mut s = String::new();
            while at(i).is_ascii_digit()
                || at(i) == '.' && at(i + 1).is_ascii_digit() && !s.contains('.')
                || at(i) == ',' && at(i + 1).is_ascii_digit() && at(i + 2).is_ascii_digit()
            {
                if at(i) != ',' {
                    s.push(at(i));
                }
                i += 1;
            }
            let multiplies = matches!(at(i), 'x' | 'X') && at(i + 1).is_ascii_digit();
            if letter(at(i)) && !multiplies || at(i) == '.' && at(i + 1).is_ascii_digit() {
                return None;
            }
            let padded = s.len() > 1 && s.starts_with('0') && !s.starts_with("0.");
            out.push(Item::Num { v: Ratio::parse(&s)?, spoken: false, padded });
        } else if matches!(c, 'x' | 'X') && !letter(at(i + 1)) && matches!(out.last(), Some(Item::Num { .. } | Item::Right)) {
            out.push(Item::Op { c: '*', spaced: before.is_whitespace(), spoken: true });
            i += 1;
        } else if letter(c) {
            let start = i;
            while letter(at(i)) || matches!(at(i), '\'' | '’') && letter(at(i + 1)) {
                i += 1;
            }
            if at(i).is_ascii_digit() {
                return None;
            }
            let raw: String = chars[start..i].iter().collect();
            out.extend(word(&raw)?);
        } else {
            let op = match c {
                '+' | '-' | '*' | '/' | '^' => Some(c),
                '−' | '–' => Some('-'),
                '×' => Some('*'),
                '÷' => Some('/'),
                _ => None,
            };
            if let Some(c) = op {
                let spaced = before.is_whitespace() || at(i + 1).is_whitespace();
                out.push(Item::Op { c, spaced, spoken: false });
            } else {
                match c {
                    '%' => out.push(Item::Percent),
                    '(' => out.push(Item::Left),
                    ')' => out.push(Item::Right),
                    '=' if chars[i + 1..].iter().all(|c| c.is_whitespace() || matches!(c, '?' | '.')) => {
                        out.push(Item::Ask { strong: true });
                    }
                    ',' | ':' if matches!(out.last(), Some(Item::Ask { .. })) => {}
                    '?' | '!' | '.' | '।' if !chars[i + 1..].iter().any(|c| c.is_alphanumeric() || is_devanagari(*c)) => {}
                    _ => return None,
                }
            }
            i += 1;
        }
    }
    Some(out)
}

fn strip_asks(mut items: &[Item]) -> (&[Item], bool, bool) {
    let (mut asked, mut strong) = (false, false);
    loop {
        items = match items {
            [Item::Ask { strong: s }, rest @ ..] | [rest @ .., Item::Ask { strong: s }] => {
                asked = true;
                strong |= s;
                rest
            }
            [rest @ .., Item::Ask { .. } | Item::Verb(_), Item::Do] => &items[..rest.len() + 1],
            _ => return (items, asked, strong),
        };
    }
}

fn join_numbers(items: &[Item]) -> Option<Vec<Item>> {
    let mut out = Vec::new();
    let mut i = 0;
    let number = |i: usize| match items.get(i) {
        Some(Item::Num { v, spoken, .. }) => Some((*v, *spoken)),
        Some(Item::Do) => Some((Ratio::whole(2), true)),
        _ => None,
    };
    while i < items.len() {
        let bare_scale = matches!(items[i], Item::Scale(_));
        if number(i).is_none() && !bare_scale {
            out.push(items[i]);
            i += 1;
            continue;
        }
        if let Item::Num { padded: true, .. } = items[i] {
            out.push(items[i]);
            i += 1;
            continue;
        }
        let mut total = Ratio::whole(0);
        let mut limit: Option<i64> = None;
        let mut any_spoken = false;
        loop {
            let (mut v, spoken) = match number(i) {
                Some(n) => {
                    i += 1;
                    n
                }
                None => (Ratio::whole(1), true),
            };
            any_spoken |= spoken;
            if spoken
                && v.d == 1
                && (20..100).contains(&v.n)
                && v.n % 10 == 0
                && let Some((ones, true)) = number(i)
                && (1..10).contains(&ones.n)
            {
                v = v.add(ones)?;
                i += 1;
            }
            let scale = if let Some(Item::Scale(s)) = items.get(i) {
                i += 1;
                Some(*s)
            } else {
                None
            };
            let group = v.mul(Ratio::whole(scale.unwrap_or(1)))?;
            if limit.is_some_and(|l| group.n >= i128::from(l).saturating_mul(group.d)) {
                return None;
            }
            total = total.add(group)?;
            limit = scale;
            if scale.is_none() || number(i).is_none() {
                break;
            }
        }
        out.push(Item::Num { v: total, spoken: any_spoken, padded: false });
    }
    Some(out)
}

fn spoken_op(c: char) -> Item {
    Item::Op { c, spaced: true, spoken: true }
}

fn verb_op(v: Verb) -> char {
    match v {
        Verb::Add => '+',
        Verb::Sub => '-',
        Verb::Mul => '*',
        Verb::Div => '/',
    }
}

type Groups = Vec<Vec<Item>>;

fn operands(items: &[Item]) -> Option<(Groups, Groups)> {
    let (mut numbers, mut gaps) = (Vec::new(), vec![Vec::new()]);
    for it in items {
        match it {
            Item::Num { .. } => {
                numbers.push(vec![*it]);
                gaps.push(Vec::new());
            }
            Item::Percent => numbers.last_mut()?.push(*it),
            Item::Of | Item::And | Item::From | Item::Inside | Item::Ko | Item::By => gaps.last_mut()?.push(*it),
            _ => return None,
        }
    }
    Some((numbers, gaps))
}

fn arrange(items: Vec<Item>) -> Option<Vec<Item>> {
    let (verb, body, leading) = match items.as_slice() {
        [Item::Verb(v), rest @ ..] => (*v, rest, true),
        [rest @ .., Item::Verb(v)] => (*v, rest, false),
        _ => {
            let mut out = Vec::new();
            let mut i = 0;
            while i < items.len() {
                match items[i] {
                    Item::Verb(v) => {
                        if items.get(i + 1) == Some(&Item::By) {
                            i += 1;
                        }
                        out.push(spoken_op(verb_op(v)));
                    }
                    Item::By => out.push(Item::By),
                    it => out.push(it),
                }
                i += 1;
            }
            return Some(out);
        }
    };
    let (mut numbers, gaps) = operands(body)?;
    if numbers.len() < 2 || numbers.len() > 2 && verb != Verb::Add {
        return None;
    }
    let between = &gaps[1];
    let after = gaps.last()?;
    let swap = verb == Verb::Sub
        && (leading && between.contains(&Item::From) || !leading && between.contains(&Item::Ko) && after.contains(&Item::From));
    if leading && verb == Verb::Sub && !swap || leading && matches!(verb, Verb::Div) && !between.contains(&Item::By) {
        return None;
    }
    if swap {
        numbers.reverse();
    }
    let mut out = Vec::new();
    for (i, n) in numbers.into_iter().enumerate() {
        if i > 0 {
            out.push(spoken_op(verb_op(verb)));
        }
        out.extend(n);
    }
    Some(out)
}

fn is_lookalike(items: &[Item], asked: bool) -> bool {
    let ops: Vec<(char, bool, bool)> = items
        .iter()
        .filter_map(|i| match i {
            Item::Op { c, spaced, spoken } => Some((*c, *spaced, *spoken)),
            Item::By => Some(('/', false, false)),
            _ => None,
        })
        .collect();
    let numbers: Vec<(Ratio, bool)> =
        items.iter().filter_map(|i| if let Item::Num { v, padded, .. } = i { Some((*v, *padded)) } else { None }).collect();
    let times = ops.len() == 1 && ops[0] == ('*', false, true);
    if times {
        return !asked;
    }
    let ambiguous = items.iter().all(|i| matches!(i, Item::Num { .. } | Item::Op { .. } | Item::By))
        && ops.iter().all(|(c, _, spoken)| matches!(c, '-' | '/') && !spoken)
        && !matches!(items.first(), Some(Item::Op { .. }));
    if !ambiguous {
        return false;
    }
    if numbers.iter().any(|(_, padded)| *padded) {
        return true;
    }
    let day_like = |r: &Ratio| r.d == 1 && (1..=31).contains(&r.n);
    if numbers.len() == 3
        && numbers.iter().filter(|(r, _)| day_like(r)).count() == 2
        && numbers.iter().any(|(r, _)| r.d == 1 && (1900..2200).contains(&r.n))
    {
        return true;
    }
    if ops.iter().any(|(_, spaced, _)| *spaced) {
        return false;
    }
    let idiom = matches!(
        numbers.iter().map(|(r, _)| r.n).collect::<Vec<_>>().as_slice(),
        [24, 7] | [9, 11] | [50, 50] | [20, 20] | [7, 11] | [26, 11]
    );
    !asked || ops.len() > 1 || idiom
}

#[derive(Clone, Copy)]
struct Value {
    r: Ratio,
    percent: bool,
}

impl Value {
    fn plain(self) -> Option<Ratio> {
        if self.percent { self.r.div(Ratio::HUNDRED) } else { Some(self.r) }
    }
}

struct Parser<'a> {
    items: &'a [Item],
    pos: usize,
    operations: usize,
}

impl Parser<'_> {
    fn op(&mut self, wanted: &[char]) -> Option<char> {
        let c = match self.items.get(self.pos)? {
            Item::Op { c, .. } => *c,
            Item::By => '/',
            _ => return None,
        };
        if !wanted.contains(&c) {
            return None;
        }
        self.pos += 1;
        self.operations += 1;
        Some(c)
    }

    fn sum(&mut self) -> Option<Value> {
        let mut left = self.product()?;
        while let Some(c) = self.op(&['+', '-']) {
            let right = self.product()?;
            let base = left.plain()?;
            let mut change = if right.percent { base.mul(right.plain()?)? } else { right.r };
            if c == '-' {
                change = change.neg();
            }
            left = Value { r: base.add(change)?, percent: false };
        }
        Some(left)
    }

    fn product(&mut self) -> Option<Value> {
        let mut left = self.signed()?;
        loop {
            let r = if self.items.get(self.pos) == Some(&Item::Of) {
                self.pos += 1;
                self.operations += 1;
                let right = self.signed()?;
                if left.percent == right.percent {
                    return None;
                }
                left.plain()?.mul(right.plain()?)?
            } else if let Some(c) = self.op(&['*', '/']) {
                let (a, b) = (left.plain()?, self.signed()?.plain()?);
                if c == '*' { a.mul(b)? } else { a.div(b)? }
            } else {
                return Some(left);
            };
            left = Value { r, percent: false };
        }
    }

    fn signed(&mut self) -> Option<Value> {
        if let Some(Item::Op { c: '-', .. }) = self.items.get(self.pos) {
            self.pos += 1;
            let v = self.power()?;
            return Some(Value { r: v.r.neg(), ..v });
        }
        self.power()
    }

    fn power(&mut self) -> Option<Value> {
        let base = self.atom()?;
        if self.op(&['^']).is_some() {
            let exponent = self.atom()?.plain()?;
            return Some(Value { r: base.plain()?.pow(exponent)?, percent: false });
        }
        Some(base)
    }

    fn atom(&mut self) -> Option<Value> {
        let r = match self.items.get(self.pos)? {
            Item::Num { v, .. } => {
                self.pos += 1;
                *v
            }
            Item::Left => {
                self.pos += 1;
                let v = self.sum()?.plain()?;
                if self.items.get(self.pos) != Some(&Item::Right) {
                    return None;
                }
                self.pos += 1;
                v
            }
            _ => return None,
        };
        let percent = self.items.get(self.pos) == Some(&Item::Percent);
        if percent {
            self.pos += 1;
        }
        Some(Value { r, percent })
    }
}

fn render(items: &[Item]) -> Option<String> {
    let mut s = String::new();
    let mut operand = false;
    for it in items {
        match it {
            Item::Num { v, .. } => {
                s.push_str(&v.show()?);
                operand = true;
            }
            Item::Percent => s.push('%'),
            Item::Left => {
                s.push('(');
                operand = false;
            }
            Item::Right => s.push(')'),
            Item::Of => {
                s.push_str(" of ");
                operand = false;
            }
            Item::Op { c: '-', .. } if !operand => s.push('-'),
            Item::Op { .. } | Item::By => {
                let c = if let Item::Op { c, .. } = it { *c } else { '/' };
                s.push_str(match c {
                    '+' => " + ",
                    '-' => " - ",
                    '*' => " × ",
                    '/' => " ÷ ",
                    _ => "^",
                });
                operand = false;
            }
            _ => return None,
        }
    }
    Some(s)
}

fn percent_first(items: Vec<Item>) -> Vec<Item> {
    match items.as_slice() {
        [amount @ Item::Num { .. }, Item::Of, rate @ Item::Num { .. }, Item::Percent] => vec![*rate, Item::Percent, Item::Of, *amount],
        _ => items,
    }
}

pub(super) fn calculate(text: &str) -> Option<Intent> {
    if text.len() > MAX_TEXT {
        return None;
    }
    let items = lex(text)?;
    let (body, asked, strong) = strip_asks(&items);
    let items = percent_first(arrange(join_numbers(body)?)?);
    if !strong && is_lookalike(&items, asked) {
        return None;
    }
    let mut parser = Parser { items: &items, pos: 0, operations: 0 };
    let value = parser.sum()?.plain()?;
    if parser.pos != items.len() || parser.operations == 0 {
        return None;
    }
    Some(Intent::Calculate { expression: render(&items)?, result: value.show()? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(s: &str) -> Option<String> {
        match calculate(s) {
            Some(Intent::Calculate { result, .. }) => Some(result),
            _ => None,
        }
    }

    #[test]
    fn arithmetic_is_exact() {
        for (q, a) in [
            ("0.1 + 0.2", "0.3"),
            ("2 + 3 * 4", "14"),
            ("(2 + 3) * 4", "20"),
            ("2 ^ 10", "1024"),
            ("10 - 3 - 2", "5"),
            ("-5 + 3", "-2"),
            ("1 / 3", "0.333333"),
            ("2 / 3", "0.666667"),
            ("1 / 3000000", "0.000000333333"),
            ("1,00,000 * 2", "200000"),
            ("200 + 18%", "236"),
            ("245 ka 18 percent kitna hota hai", "44.1"),
            ("what is 18 percent of 245?", "44.1"),
            ("add 5 and 6", "11"),
            ("5 aur 6 aur 7 jod do", "18"),
            ("subtract 5 from 20", "15"),
            ("37 ko 100 me se ghatao", "63"),
            ("20 ko 4 se divide karo", "5"),
            ("divide 20 by 4", "5"),
            ("multiply 5 by 6", "30"),
            ("5 multiplied by 6", "30"),
            ("5 guna 6", "30"),
            ("do plus do", "4"),
            ("twenty five plus one hundred", "125"),
            ("do hazar paanch sau bees plus ek", "2521"),
            ("१२ + ८", "20"),
            ("12 x 5", "60"),
            ("1920x1080 kitna hota hai", "2073600"),
            ("what is 10/2", "5"),
            ("500 rupaye ka 18 percent", "90"),
        ] {
            assert_eq!(calc(q).as_deref(), Some(a), "{q}");
        }
    }

    #[test]
    fn numbers_that_are_not_sums() {
        for q in [
            "",
            "5",
            "24/7",
            "what is 24/7",
            "12/05/2001",
            "12-05-2001",
            "12 - 5 - 2001",
            "2026-03-11",
            "555-1234",
            "98765 43210",
            "+91-9876543210",
            "+91 98765 43210",
            "1920x1080",
            "4x4",
            "5 / 0",
            "5 % 0",
            "0 ^ 0",
            "2 ^ 9999999",
            "5 +",
            "* 5",
            "(5 + 3",
            "5 + + 3",
            "2 + 2 = 5",
            "5 5 + 1",
            "3-2",
            "1.2.3 + 4",
            "50%",
            "7 se 8",
            "c++ 11",
            "5 ka 6",
            "999999999999999 ^ 64",
            "9999999999999999 + 1",
        ] {
            assert_eq!(calc(q), None, "{q}");
        }
    }

    #[test]
    fn expression_is_readable() {
        for (q, e) in [("12 plus 7 into 3", "12 + 7 × 3"), ("245 ka 18 percent", "18% of 245"), ("(2+3)*-4", "(2 + 3) × -4")] {
            assert!(matches!(calculate(q), Some(Intent::Calculate { expression, .. }) if expression == e), "{q}");
        }
    }
}
