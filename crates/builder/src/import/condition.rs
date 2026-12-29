//! Conditions such as `not a and (b or c)`.

/// What is known about a condition before the program is installed.
#[derive(Clone, Debug, PartialEq)]
pub enum Truth {
    Always,
    Never,
    /// It depends on this single thing.
    If(String),
    /// It is more complicated than a project file can say.
    Unclear,
}

impl Truth {
    pub fn or(self, other: Truth) -> Truth {
        match (self, other) {
            (Truth::Always, _) | (_, Truth::Always) => Truth::Always,
            (Truth::Never, other) | (other, Truth::Never) => other,
            (a, b) if a == b => a,
            _ => Truth::Unclear,
        }
    }

    pub fn and(self, other: Truth) -> Truth {
        match (self, other) {
            (Truth::Never, _) | (_, Truth::Never) => Truth::Never,
            (Truth::Always, other) | (other, Truth::Always) => other,
            (a, b) if a == b => a,
            _ => Truth::Unclear,
        }
    }

    pub fn not(self) -> Truth {
        match self {
            Truth::Always => Truth::Never,
            Truth::Never => Truth::Always,
            _ => Truth::Unclear,
        }
    }
}

/// `lookup` knows the names. Without any text, the condition is always met.
pub fn condition(text: &str, lookup: &mut dyn FnMut(&str) -> Truth) -> Truth {
    let tokens = tokens(text);
    let mut parser = Parser { tokens: &tokens, lookup };
    if tokens.is_empty() { Truth::Always } else { parser.any() }
}

/// Words with their arguments, and brackets.
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut depth = 0;
    let mut open = false;
    for c in text.chars() {
        let word = open && out.last().is_some_and(|last| !is_operator(last));
        match c {
            // Brackets right behind a name contain arguments.
            '(' if depth > 0 || word => depth += 1,
            ')' if depth > 0 => {
                depth -= 1;
                if let Some(last) = out.last_mut() {
                    last.push(')');
                }
                continue;
            }
            '(' | ')' => {
                out.push(c.to_string());
                open = false;
                continue;
            }
            c if c.is_whitespace() && depth == 0 => {
                open = false;
                continue;
            }
            _ => {}
        }
        match out.last_mut().filter(|_| open) {
            Some(last) => last.push(c),
            None => out.push(c.to_string()),
        }
        open = true;
    }
    out
}

fn is_operator(word: &str) -> bool {
    ["and", "or", "not"].iter().any(|operator| word.eq_ignore_ascii_case(operator))
}

struct Parser<'a> {
    tokens: &'a [String],
    lookup: &'a mut dyn FnMut(&str) -> Truth,
}

impl Parser<'_> {
    fn next_is(&mut self, word: &str) -> bool {
        let is = self.tokens.first().is_some_and(|token| token.eq_ignore_ascii_case(word));
        if is {
            self.tokens = &self.tokens[1..];
        }
        is
    }

    /// Names without anything between them mean one of them.
    fn any(&mut self) -> Truth {
        let mut truth = self.all();
        while self.next_is("or") || self.tokens.first().is_some_and(|token| token != ")") {
            truth = truth.or(self.all());
        }
        truth
    }

    fn all(&mut self) -> Truth {
        let mut truth = self.single();
        while self.next_is("and") {
            truth = truth.and(self.single());
        }
        truth
    }

    fn single(&mut self) -> Truth {
        if self.next_is("not") {
            return self.single().not();
        }
        if self.next_is("(") {
            let truth = self.any();
            self.next_is(")");
            return truth;
        }
        let Some((name, rest)) = self.tokens.split_first() else { return Truth::Unclear };
        self.tokens = rest;
        (self.lookup)(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_are_simplified() {
        let decide = |text: &str| {
            condition(text, &mut |name| match name {
                "yes" => Truth::Always,
                "no" => Truth::Never,
                "Check('a (b)', c)" => Truth::Unclear,
                name => Truth::If(name.to_owned()),
            })
        };
        let only = |name: &str| Truth::If(name.to_owned());
        assert_eq!(decide(""), Truth::Always);
        assert_eq!(decide("docs\\en"), only("docs\\en"));
        assert_eq!(decide("a or no"), only("a"));
        assert_eq!(decide("a yes"), Truth::Always);
        assert_eq!(decide("not no and a"), only("a"));
        assert_eq!(decide("a and (no or not yes)"), Truth::Never);
        assert_eq!(decide("a b"), Truth::Unclear);
        assert_eq!(decide("not a"), Truth::Unclear);
        assert_eq!(decide("no and Check('a (b)', c)"), Truth::Never);
        assert_eq!(decide("not(no) and a"), only("a"));
        assert_eq!(decide("("), Truth::Unclear);
    }
}
