//! The languages that people have chosen in their system.

/// Codes such as `de-AT` or `zh-Hans-CN`, the best one first.
#[cfg(windows)]
pub fn preferred() -> Vec<String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut len) = (0, 0);
    // SAFETY: the first call only asks for the size, the second one gets a buffer of exactly that size.
    unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, null_mut(), &mut len);
        let mut buffer = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut len) == 0 {
            return Vec::new();
        }
        buffer.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// Codes such as `de-AT` or `zh-Hans-CN`, the best one first.
#[cfg(target_os = "macos")]
pub fn preferred() -> Vec<String> {
    let output =
        std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output();
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    text.lines()
        .map(|l| l.trim().trim_matches([',', '"']).to_owned())
        .filter(|l| !l.is_empty() && !l.starts_with(['(', ')']))
        .collect()
}

/// Codes such as `de-AT` or `sr-RS-Latn`, the best one first.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn preferred() -> Vec<String> {
    from_variables(|name| std::env::var(name).ok())
}

/// `LANGUAGE` is a list and has priority, then one of the usual variables follows.
#[cfg(all(unix, not(target_os = "macos")))]
fn from_variables(variable: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let list = variable("LANGUAGE").unwrap_or_default();
    let single =
        ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().filter_map(&variable).find(|value| !value.is_empty());
    list.split(':')
        .map(str::to_owned)
        .chain(single)
        .map(|language| {
            let name = language.split(['.', '@']).next().unwrap_or_default().replace('_', "-");
            // The alphabet, as in `sr_RS.UTF-8@latin`, matters.
            if language.ends_with("@latin") { format!("{name}-Latn") } else { name }
        })
        .filter(|name| !name.is_empty() && name != "C" && name != "POSIX")
        .collect()
}

#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use super::from_variables;

    #[test]
    fn the_list_comes_first() {
        let find = |all: &[(&str, &str)]| {
            from_variables(|name| all.iter().find(|(n, _)| *n == name).map(|(_, v)| (*v).to_owned()))
        };
        assert_eq!(find(&[("LANG", "de_AT.UTF-8")]), ["de-AT"]);
        assert_eq!(find(&[("LANGUAGE", "sv:da"), ("LC_ALL", ""), ("LANG", "de_DE")]), ["sv", "da", "de-DE"]);
        assert_eq!(find(&[("LANG", "sr_RS.UTF-8@latin")]), ["sr-RS-Latn"]);
        assert_eq!(find(&[("LC_ALL", "C.UTF-8"), ("LANG", "de_DE")]), Vec::<String>::new());
    }
}
