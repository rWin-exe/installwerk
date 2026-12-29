//! The way through the statements: conditions, jumps and calls.

use super::{Reader, source::Statement};
use crate::import::{condition::Truth, sketch::When};
use std::collections::HashMap;

/// What the statements belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Before the installation: only settings for everything that follows count.
    Prepare,
    Install,
    Uninstall,
}

/// A condition that is open.
struct Block {
    /// Whether the current branch runs.
    now: Truth,
    /// Whether one of the branches before has run.
    before: Truth,
    /// The way it is written in the script.
    text: String,
    is_else: bool,
}

/// Versions of Windows that Installwerk does not support any more.
const OLD_WINDOWS: [&str; 15] = [
    "95", "98", "me", "nt4", "2000", "xp", "2003", "vista", "2008", "7", "2008r2", "8", "2012", "8.1",
    "2012r2",
];

impl Reader<'_> {
    pub(super) fn follow(&mut self, statements: &[Statement], when: &When, mode: Mode) {
        self.walk(statements, when, None, mode, 0);
    }

    fn walk(&mut self, statements: &[Statement], when: &When, outer: Option<&str>, mode: Mode, depth: usize) {
        let skipped = jumps(statements);
        let mut blocks: Vec<Block> = Vec::new();
        for (statement, skipped) in statements.iter().zip(skipped) {
            let command = statement.command();
            let rest = &statement.words[1..];
            let decide = |reader: &Self| {
                let truth = reader.decide(rest);
                if command.contains("unless") || command.contains("ifnot") { truth.not() } else { truth }
            };
            match command.as_str() {
                "${if}" | "${unless}" | "${ifnot}" => {
                    let now = decide(self);
                    blocks.push(Block { now, before: Truth::Never, text: rest.join(" "), is_else: false });
                }
                "${andif}" | "${andunless}" | "${andifnot}" | "${orif}" | "${orunless}" | "${orifnot}" => {
                    let truth = decide(self);
                    if let Some(block) = blocks.last_mut() {
                        let now = std::mem::replace(&mut block.now, Truth::Never);
                        block.now = if command.starts_with("${and") { now.and(truth) } else { now.or(truth) };
                        block.text +=
                            &format!(" {} {}", command.trim_matches(['$', '{', '}']), rest.join(" "));
                    }
                }
                "${else}" | "${elseif}" | "${elseunless}" | "${elseifnot}" => {
                    let truth = if command == "${else}" { Truth::Always } else { decide(self) };
                    if let Some(block) = blocks.last_mut() {
                        block.before = block.before.clone().or(block.now.clone());
                        block.now = block.before.clone().not().and(truth);
                        block.is_else = command == "${else}";
                        if !block.is_else {
                            block.text = rest.join(" ");
                        }
                    }
                }
                "${while}" | "${do}" | "${dowhile}" | "${dountil}" | "${for}" | "${foreach}"
                | "${switch}" | "${select}" => {
                    let text = rest.join(" ");
                    blocks.push(Block { now: Truth::Unclear, before: Truth::Never, text, is_else: false });
                }
                "${endif}" | "${endunless}" | "${endwhile}" | "${loop}" | "${loopwhile}" | "${loopuntil}"
                | "${next}" | "${endswitch}" | "${endselect}" => drop(blocks.pop()),
                "${break}" | "${continue}" | "${default}" | "${caseelse}" | "${ifthen}" | "${ifcmd}" => {}
                _ if command.starts_with("${case") || command.starts_with("${exit") => {}
                _ => {
                    if blocks.iter().any(|block| block.now == Truth::Never) {
                        continue;
                    }
                    let mut when = when.clone();
                    let mut unclear: Vec<String> = outer.map(str::to_owned).into_iter().collect();
                    for block in &blocks {
                        match &block.now {
                            Truth::If(component) => {
                                when.component = when.component.or(Some(component.clone()))
                            }
                            Truth::Unclear => {
                                let how = if block.is_else { "is not met" } else { "is met" };
                                unclear.push(format!("\"{}\" {how}", block.text));
                            }
                            _ => {}
                        }
                    }
                    unclear.extend(skipped.map(|jump| format!("\"{jump}\" allows it")));
                    unclear.dedup();
                    let unclear = (!unclear.is_empty()).then(|| unclear.join(" and "));
                    if command != "call" {
                        self.command(statement, &when, unclear.as_deref(), mode);
                        continue;
                    }
                    let name = statement.word(1).to_lowercase();
                    if let Some(statements) = self
                        .functions
                        .get(&name)
                        .map(|function| function.statements.clone())
                        .filter(|_| depth < 10)
                    {
                        self.followed.push(name);
                        self.walk(&statements, &when, unclear.as_deref(), mode, depth + 1);
                    }
                }
            }
        }
    }

    /// Whether a condition of `LogicLib` is met on every computer that Installwerk supports.
    fn decide(&self, words: &[String]) -> Truth {
        let Some(first) = words.first() else { return Truth::Unclear };
        let name = first.trim_start_matches("${").trim_end_matches('}').to_lowercase();
        let on = |yes: bool| if yes { Truth::Always } else { Truth::Never };
        if first == "!" || name == "not" {
            return self.decide(&words[1..]).not();
        }
        if first.starts_with("${") {
            let build = words.get(1).and_then(|build| build.parse::<u32>().ok());
            let windows =
                |start: &str| name.strip_prefix(start).map(|version| OLD_WINDOWS.contains(&version));
            return match (name.as_str(), build) {
                ("runningx64" | "isnativeamd64" | "iswow64" | "isnt", _) => Truth::Always,
                ("isnativearm64" | "isnativeia32", _) => Truth::Never,
                ("atleastwin10", _) => Truth::Always,
                ("atleastbuild", Some(build)) if build <= 10240 => Truth::Always,
                ("atmostbuild", Some(build)) if build < 10240 => Truth::Never,
                ("sectionisselected", _) => {
                    let section = words
                        .get(1)
                        .map(|id| id.trim_start_matches("${").trim_end_matches('}').to_lowercase());
                    match section.and_then(|section| self.parts.get(&section)) {
                        Some(part) => Truth::If(part.clone()),
                        None => Truth::Unclear,
                    }
                }
                _ if windows("atleastwin") == Some(true) => Truth::Always,
                _ if windows("atmostwin") == Some(true) || windows("iswin") == Some(true) => Truth::Never,
                _ => Truth::Unclear,
            };
        }
        let [a, operator, b] = words else { return Truth::Unclear };
        if a.eq_ignore_ascii_case("$multiuser.installmode") && operator == "==" {
            return match self.sketch.scope {
                Some("machine") => on(b.eq_ignore_ascii_case("allusers")),
                Some("user") => on(b.eq_ignore_ascii_case("currentuser")),
                _ => Truth::Unclear,
            };
        }
        let (Ok(a), Ok(b)) = (self.plain(a), self.plain(b)) else { return Truth::Unclear };
        let number = |text: &str| text.trim().parse::<i64>().unwrap_or(0);
        match operator.to_lowercase().as_str() {
            "==" => on(a.eq_ignore_ascii_case(&b)),
            "!=" => on(!a.eq_ignore_ascii_case(&b)),
            "s==" => on(a == b),
            "s!=" => on(a != b),
            "=" => on(number(&a) == number(&b)),
            "<>" => on(number(&a) != number(&b)),
            _ => Truth::Unclear,
        }
    }
}

/// Finds for every statement the jump that may leave it out.
fn jumps(statements: &[Statement]) -> Vec<Option<String>> {
    let is_label = |statement: &Statement| statement.words.len() == 1 && statement.words[0].ends_with(':');
    let labels: HashMap<String, usize> = statements
        .iter()
        .enumerate()
        .filter(|(_, statement)| is_label(statement))
        .map(|(i, statement)| (statement.words[0].trim_end_matches(':').to_lowercase(), i))
        .collect();
    let mut out: Vec<Option<String>> = vec![None; statements.len()];
    for (i, statement) in statements.iter().enumerate() {
        let command = statement.command();
        let words = &statement.words;
        let targets: Vec<&String> = match command.as_str() {
            "goto" => words.iter().skip(1).collect(),
            "iffileexists" | "iswindow" => words.iter().skip(2).collect(),
            "strcmp" | "strcmps" | "intcmp" | "intcmpu" | "int64cmp" | "int64cmpu" | "intptrcmp"
            | "intptrcmpu" => words.iter().skip(3).collect(),
            // `MessageBox MB_YESNO "Really?" IDYES yes IDNO no`
            "messagebox" => {
                let answers = words.iter().zip(words.iter().skip(1));
                answers.filter(|(answer, _)| answer.starts_with("ID")).map(|(_, target)| target).collect()
            }
            command if command.starts_with("if") => words.iter().skip(1).collect(),
            _ => continue,
        };
        let text = match command.as_str() {
            // Whatever has led to it is the reason.
            "goto" => out[i].clone().unwrap_or_else(|| statement.text()),
            "messagebox" => format!("MessageBox {}", statement.word(2)),
            _ => {
                let own = words.len() - targets.len();
                words[..own].join(" ")
            }
        };
        for target in targets {
            let end = match target.strip_prefix('+').and_then(|count| count.parse::<usize>().ok()) {
                Some(count) => {
                    let mut later = (i + 1..statements.len()).filter(|k| !is_label(&statements[*k]));
                    later.nth(count.saturating_sub(1)).unwrap_or(statements.len())
                }
                // Jumps back only repeat something.
                None => labels.get(&target.to_lowercase()).copied().unwrap_or(0),
            };
            for reason in out.iter_mut().take(end).skip(i + 1) {
                reason.get_or_insert_with(|| text.clone());
            }
        }
    }
    out
}
