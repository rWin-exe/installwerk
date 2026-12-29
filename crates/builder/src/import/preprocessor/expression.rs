//! Expressions of the preprocessor: values, signs and functions.

use super::{Body, Macro, Preprocessor, exists};
use crate::scaffold::programs::details;
use installwerk_core::Os;
use std::{iter::Peekable, path::Path, vec::IntoIter};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Number(i64),
    Text(String),
}

impl Value {
    pub fn text(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Number(number) => number.to_string(),
            Value::Text(text) => text.clone(),
        }
    }

    fn number(&self) -> i64 {
        match self {
            Value::Null => 0,
            Value::Number(number) => *number,
            Value::Text(text) => text.trim().parse().unwrap_or(0),
        }
    }

    pub fn is_true(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Number(number) => *number != 0,
            Value::Text(text) => !text.is_empty(),
        }
    }

    /// What it depends on, if that is not known.
    pub fn unknown(&self) -> Option<String> {
        let Value::Text(text) = self else { return None };
        let start = text.find("{?").or_else(|| text.find("{!"))?;
        let end = text[start..].find('}')? + start;
        Some(text[start + 2..end].to_owned())
    }
}

pub fn unknown(what: &str) -> Value {
    Value::Text(format!("{{{}}}", what.replace(['{', '}'], "")))
}

/// Four numbers of a version as one.
pub fn version(parts: &[i64]) -> i64 {
    (0..4).fold(0, |all, i| (all << 8) | parts.get(i).copied().unwrap_or(0))
}

/// Functions of the preprocessor that matter for names, versions and paths.
pub fn function(name: &str, args: &[Value], folder: &Path) -> Value {
    let text = |i: usize| args.get(i).map(Value::text).unwrap_or_default();
    let number = |i: usize| args.get(i).map_or(0, Value::number);
    let flag = |on: bool| Value::Number(on.into());
    let path = || text(0).replace('/', "\\");
    let split_name = |path: &str| path.rfind('\\').map_or(0, |i| i + 1);
    if let Some(open) =
        args.iter().find_map(Value::unknown).filter(|_| !["str", "stringchange"].contains(&name))
    {
        // Whatever is made from something unknown is just as unknown. A name of its own can still be used.
        let whole = args.len() == 1 && text(0) == format!("{{?{open}}}");
        return if whole { args[0].clone() } else { unknown(&format!("!{open}")) };
    }
    match name {
        "str" => Value::Text(text(0)),
        "int" => Value::Number(number(0)),
        "len" => Value::Number(text(0).chars().count() as i64),
        "lowercase" => Value::Text(text(0).to_lowercase()),
        "uppercase" => Value::Text(text(0).to_uppercase()),
        "trim" => Value::Text(text(0).trim().into()),
        "stringchange" => Value::Text(text(0).replace(&text(1), &text(2))),
        "copy" => {
            let count = args.get(2).map_or(usize::MAX, |n| n.number().max(0) as usize);
            Value::Text(text(0).chars().skip((number(1) - 1).max(0) as usize).take(count).collect())
        }
        "pos" => Value::Number(text(1).find(&text(0)).map_or(0, |i| i as i64 + 1)),
        "rpos" => Value::Number(text(1).rfind(&text(0)).map_or(0, |i| i as i64 + 1)),
        "sametext" => flag(text(0).eq_ignore_ascii_case(&text(1))),
        "samestr" => flag(text(0) == text(1)),
        "addquotes" => Value::Text(format!("\"{}\"", text(0))),
        "addbackslash" if text(0).ends_with('\\') || text(0).is_empty() => Value::Text(text(0)),
        "addbackslash" => Value::Text(text(0) + "\\"),
        "removebackslash" | "removebackslashunlessroot" => Value::Text(text(0).trim_end_matches('\\').into()),
        "extractfilename" => Value::Text(path()[split_name(&path())..].into()),
        "extractfilepath" => Value::Text(path()[..split_name(&path())].into()),
        "extractfiledir" => Value::Text(path()[..split_name(&path())].trim_end_matches('\\').into()),
        "extractfileext" => Value::Text(path().rsplit_once('.').map_or("", |(_, ending)| ending).into()),
        "removefileext" => Value::Text(path().rsplit_once('.').map_or(path(), |(name, _)| name.to_owned())),
        "changefileext" => {
            let name = path().rsplit_once('.').map_or(path(), |(name, _)| name.to_owned());
            Value::Text(name + "." + text(1).trim_start_matches('.'))
        }
        "fileexists" | "direxists" => flag(exists(folder, &text(0))),
        "encodever" => Value::Number(version(&args.iter().map(Value::number).collect::<Vec<_>>())),
        "format" => {
            let mut values = args[1.min(args.len())..].iter();
            let mut out = String::new();
            let format = text(0);
            let mut parts = format.split('%');
            out.push_str(parts.next().unwrap_or_default());
            for part in parts {
                out.push_str(&values.next().map(Value::text).unwrap_or_default());
                out.extend(part.chars().skip(1));
            }
            Value::Text(out)
        }
        // The same variable can be read while building.
        "getenv" => unknown(&format!("?{}", text(0))),
        "getdatetimestring" if text(0).eq_ignore_ascii_case("yyyy") => Value::Text(year().to_string()),
        "getversionnumbersstring"
        | "getfileversion"
        | "getfileversionstring"
        | "getfileproductversion"
        | "getstringfileinfo"
        | "getfilecompany"
        | "getfilecopyright"
        | "getfiledescription" => {
            let file = text(0).replace('\\', "/");
            let path = folder.join(&file);
            if !path.is_file() {
                return unknown(&format!("!the file {file}, which is not there yet"));
            }
            let details = details(&path, Os::Windows);
            let wanted = if name == "getstringfileinfo" { text(1).to_lowercase() } else { name.to_owned() };
            let value = match wanted.as_str() {
                w if w.contains("company") => details.publisher,
                w if w.contains("copyright") => details.copyright,
                w if w.contains("description") || w.contains("productname") => details.name,
                _ => details.version,
            };
            if value.is_empty() {
                unknown(&format!("!the file {file}, which does not say it"))
            } else {
                Value::Text(value)
            }
        }
        "error" | "warning" | "message" | "pragma" => Value::Null,
        _ => unknown(&format!("!the function {name}")),
    }
}

fn year() -> u64 {
    let days =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
            / 86_400;
    // Good enough for a copyright notice: at most a day off at the turn of the year.
    1970 + (days as f64 / 365.2425) as u64
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Name(String),
    Number(i64),
    Text(String),
    Sign(&'static str),
}

const SIGNS: [&str; 19] =
    ["==", "!=", "<=", ">=", "&&", "||", "<", ">", "+", "-", "*", "/", "%", "!", "?", ":", "(", ")", ","];

fn tokens(expression: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = expression.trim_start();
    while let Some(first) = rest.chars().next() {
        let len = match first {
            '"' | '\'' => {
                // Two quotation marks stand for one inside of the text.
                let mut text = String::new();
                let mut chars = rest.char_indices().skip(1).peekable();
                let mut end = rest.len();
                while let Some((i, c)) = chars.next() {
                    if c != first {
                        text.push(c);
                    } else if chars.next_if(|(_, next)| *next == first).is_some() {
                        text.push(first);
                    } else {
                        end = i + 1;
                        break;
                    }
                }
                out.push(Token::Text(text));
                end
            }
            c if c.is_ascii_digit() => {
                let end = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
                let digits = rest[..end].trim_end_matches(['l', 'L', 'u', 'U']);
                let number = match digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")) {
                    Some(hex) => i64::from_str_radix(hex, 16),
                    None => digits.parse(),
                };
                out.push(Token::Number(number.unwrap_or(0)));
                end
            }
            c if c.is_alphabetic() || c == '_' => {
                let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
                out.push(Token::Name(rest[..end].to_owned()));
                end
            }
            c => match SIGNS.iter().find(|sign| rest.starts_with(**sign)) {
                Some(sign) => {
                    out.push(Token::Sign(sign));
                    sign.len()
                }
                None => c.len_utf8(),
            },
        };
        rest = rest[len..].trim_start();
    }
    out
}

pub fn evaluate(preprocessor: &mut Preprocessor, expression: &str, folder: &Path) -> Value {
    let tokens = tokens(expression).into_iter().peekable();
    Evaluation { preprocessor, tokens, folder }.choice()
}

struct Evaluation<'a> {
    preprocessor: &'a mut Preprocessor,
    tokens: Peekable<IntoIter<Token>>,
    folder: &'a Path,
}

impl Evaluation<'_> {
    fn sign(&mut self, wanted: &[&'static str]) -> Option<&'static str> {
        let is = |token: &Token| matches!(token, Token::Sign(sign) if wanted.contains(sign));
        match self.tokens.next_if(is) {
            Some(Token::Sign(sign)) => Some(sign),
            _ => None,
        }
    }

    fn choice(&mut self) -> Value {
        let condition = self.any();
        if self.sign(&["?"]).is_none() {
            return condition;
        }
        let yes = self.choice();
        self.sign(&[":"]);
        let no = self.choice();
        if condition.is_true() && condition.unknown().is_none() { yes } else { no }
    }

    fn any(&mut self) -> Value {
        let mut value = self.all();
        while self.sign(&["||"]).is_some() {
            let other = self.all();
            let known = |v: &Value| v.unknown().is_none() && v.is_true();
            value = match (&value, &other) {
                (a, b) if known(a) || known(b) => Value::Number(1),
                (a, _) if a.unknown().is_some() => value,
                _ => other,
            };
        }
        value
    }

    fn all(&mut self) -> Value {
        let mut value = self.comparison();
        while self.sign(&["&&"]).is_some() {
            let other = self.comparison();
            value = match (&value, &other) {
                (a, b) if !a.is_true() || !b.is_true() => Value::Number(0),
                (a, _) if a.unknown().is_some() => value,
                _ => other,
            };
        }
        value
    }

    fn comparison(&mut self) -> Value {
        let left = self.sum();
        let Some(sign) = self.sign(&["==", "!=", "<=", ">=", "<", ">"]) else { return left };
        let right = self.sum();
        if let Some(open) = [&left, &right].into_iter().find(|v| v.unknown().is_some()) {
            return open.clone();
        }
        let order = match (&left, &right) {
            (Value::Text(_), _) | (_, Value::Text(_)) => left.text().cmp(&right.text()),
            _ => left.number().cmp(&right.number()),
        };
        let holds = match sign {
            "==" => order.is_eq(),
            "!=" => order.is_ne(),
            "<=" => order.is_le(),
            ">=" => order.is_ge(),
            "<" => order.is_lt(),
            _ => order.is_gt(),
        };
        Value::Number(holds.into())
    }

    fn sum(&mut self) -> Value {
        let mut value = self.product();
        while let Some(sign) = self.sign(&["+", "-"]) {
            let other = self.product();
            value = match (&value, &other) {
                (Value::Text(_), _) | (_, Value::Text(_)) if sign == "+" => {
                    Value::Text(value.text() + &other.text())
                }
                _ if sign == "+" => Value::Number(value.number().wrapping_add(other.number())),
                _ => Value::Number(value.number().wrapping_sub(other.number())),
            };
        }
        value
    }

    fn product(&mut self) -> Value {
        let mut value = self.single();
        while let Some(sign) = self.sign(&["*", "/", "%"]) {
            let (a, b) = (value.number(), self.single().number());
            value = Value::Number(match sign {
                "*" => a.wrapping_mul(b),
                "/" => a.checked_div(b).unwrap_or(0),
                _ => a.checked_rem(b).unwrap_or(0),
            });
        }
        value
    }

    fn single(&mut self) -> Value {
        if self.sign(&["!"]).is_some() {
            let value = self.single();
            return if value.unknown().is_some() { value } else { Value::Number((!value.is_true()).into()) };
        }
        if self.sign(&["-"]).is_some() {
            return Value::Number(self.single().number().wrapping_neg());
        }
        if self.sign(&["("]).is_some() {
            let value = self.choice();
            self.sign(&[")"]);
            return value;
        }
        match self.tokens.next() {
            Some(Token::Number(number)) => Value::Number(number),
            Some(Token::Text(text)) => Value::Text(text),
            Some(Token::Name(name)) if name.eq_ignore_ascii_case("defined") => {
                let bracket = self.sign(&["("]).is_some();
                let name = match self.tokens.next() {
                    Some(Token::Name(name)) => name.to_lowercase(),
                    _ => String::new(),
                };
                if bracket {
                    self.sign(&[")"]);
                }
                Value::Number(self.preprocessor.names.contains_key(&name).into())
            }
            Some(Token::Name(name)) => self.named(&name),
            _ => Value::Null,
        }
    }

    fn named(&mut self, name: &str) -> Value {
        let key = name.to_lowercase();
        if self.sign(&["("]).is_some() {
            let mut args = Vec::new();
            while self.tokens.peek().is_some() && self.sign(&[")"]).is_none() {
                args.push(self.choice());
                self.sign(&[","]);
            }
            return self.preprocessor.call(&key, args, self.folder);
        }
        match self.preprocessor.names.get(&key).cloned() {
            Some(Macro { body: Body::Value(value), .. }) => value,
            // A macro whose parameters all have usual values.
            Some(_) => self.preprocessor.call(&key, Vec::new(), self.folder),
            None => unknown(&format!("?{name}")),
        }
    }
}
