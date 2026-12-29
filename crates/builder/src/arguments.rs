//! Lists of arguments in a single field.

/// Writes arguments like in a terminal: spaces separate them, and quotation marks keep them together. Those that belong to
/// an argument get a backslash in front of them, and backslashes before quotation marks are doubled, as on Windows.
pub fn join(list: &[String]) -> String {
    let quote = |word: &String| {
        if !word.is_empty() && !word.contains([' ', '\t', '"']) {
            return word.clone();
        }
        let mut out = String::from("\"");
        let mut slashes = 0;
        for c in word.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => out.extend(std::iter::repeat_n('\\', slashes + 1)),
                _ => {}
            }
            if c != '\\' {
                slashes = 0;
            }
            out.push(c);
        }
        out.extend(std::iter::repeat_n('\\', slashes));
        out + "\""
    };
    list.iter().map(quote).collect::<Vec<_>>().join(" ")
}

/// The opposite of [`join`].
pub fn split(text: &str) -> Vec<String> {
    let mut list = Vec::new();
    let mut word: Option<String> = None;
    let (mut quoted, mut slashes) = (false, 0usize);
    for c in text.chars() {
        match c {
            '"' => {
                let word = word.get_or_insert_default();
                word.truncate(word.len() - slashes.div_ceil(2));
                if slashes % 2 == 1 { word.push('"') } else { quoted = !quoted }
            }
            c if c.is_whitespace() && !quoted => list.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
    }
    list.extend(word);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_written_as_in_a_terminal() {
        let list = split("--folder \"{app}/my files\" -v  \"\"");
        assert_eq!(list, ["--folder", "{app}/my files", "-v", ""]);
        let special = [
            r#"--title="Acme""#,
            r"C:\dir\",
            r"C:\my dir\",
            r#"say \"hi\""#,
            r#"\\""#,
            "O'Brien",
            r"\\server\x y",
            "",
        ];
        for list in [list, special.map(str::to_owned).to_vec()] {
            assert_eq!(split(&join(&list)), list);
        }
        assert_eq!(join(&[r"C:\dir\".into(), "a b".into()]), r#"C:\dir\ "a b""#);
    }
}
