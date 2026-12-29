//! Versions in the notation of each package manager. What people write as `2.0.0-beta.1` has to be older than `2.0.0`
//! for all of them, so that everybody who tries a version beforehand gets the finished one later.

use crate::project::Format;

/// `2.0.0-beta.1+7` in its parts.
struct Parts<'a> {
    /// `2.0.0`
    main: &'a str,
    /// `beta` and `[1]`; every package manager knows these four: alpha, beta, pre and rc.
    stage: Option<(&'static str, Vec<u64>)>,
    /// `7`
    build: Option<u64>,
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

fn plain(version: &str) -> &str {
    version.trim().trim_start_matches(['v', 'V'])
}

fn parts(version: &str) -> Parts<'_> {
    let (text, build) = plain(version).split_once('+').unwrap_or((plain(version), ""));
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let (main, rest) = text.split_at(end);
    let word: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_alphabetic())
        .take_while(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let stage = match word.as_str() {
        "a" | "alpha" => "alpha",
        "b" | "beta" => "beta",
        "c" | "rc" => "rc",
        _ => "pre",
    };
    Parts {
        main: main.trim_end_matches('.'),
        stage: (!rest.is_empty()).then(|| (stage, numbers(rest))),
        build: numbers(build).pop(),
    }
}

pub fn notation(version: &str, format: Format) -> String {
    if matches!(format, Format::Deb | Format::Rpm | Format::Slackware) {
        // Slackware does not compare versions. It only needs the hyphens for itself.
        let hyphen = if format == Format::Slackware { '_' } else { '~' };
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '+' || c == hyphen;
        let sign = |c: char| if c == '-' { hyphen } else { c };
        return plain(version).chars().map(sign).map(|c| if valid(c) { c } else { '.' }).collect();
    }
    let Parts { main, stage, build } = parts(version);
    let mut out = main.to_owned();
    if let Some((stage, mut numbers)) = stage {
        match format {
            Format::Eopkg | Format::Pisi | Format::Gpkg | Format::Apk => out.push('_'),
            Format::Pkg => out.push('.'),
            _ => {}
        }
        out.push_str(stage);
        // Solus and PisiLinux insist on a number, and Alpine and Gentoo allow only one.
        let counted = matches!(format, Format::Eopkg | Format::Pisi);
        if numbers.is_empty() && counted {
            numbers.push(0);
        }
        let separator = if matches!(format, Format::Apk | Format::Gpkg) { "_p" } else { "." };
        out.push_str(&numbers.iter().map(u64::to_string).collect::<Vec<_>>().join(separator));
        // There is no room for a second addition.
        if counted {
            return out;
        }
    }
    if let Some(build) = build {
        out.push_str(match format {
            Format::Eopkg | Format::Pisi | Format::Gpkg | Format::Apk => "_p",
            Format::Xbps => "pl",
            _ => "+",
        });
        out.push_str(&build.to_string());
    }
    out
}

/// Windows Installer knows three numbers with limits, and ignores a fourth one. Years are the only larger ones that are
/// common, so 2026.12 becomes 26.12. `None` if there is no room for the version.
pub fn windows(version: &str) -> Option<String> {
    let mut numbers = numbers(parts(version).main);
    numbers.resize(numbers.len().clamp(3, 4), 0);
    if (2000..=2255).contains(&numbers[0]) {
        numbers[0] -= 2000;
    }
    let fits = numbers.iter().zip([255, 255, 65_535, 65_535]).all(|(number, most)| *number <= most);
    fits.then(|| numbers.iter().map(u64::to_string).collect::<Vec<_>>().join("."))
}

/// Solus and PisiLinux count releases besides the version. This number grows with the version: 1.4.0 becomes 1004000.
pub fn release(version: &str) -> u64 {
    let Parts { main, stage, .. } = parts(version);
    let mut numbers = numbers(main).into_iter().chain([0, 0, 0]);
    let mut next = || numbers.next().unwrap_or(0);
    let number =
        (next().saturating_mul(1000).saturating_add(next())).saturating_mul(1000).saturating_add(next());
    // The finished version comes afterwards.
    number.saturating_sub(u64::from(stage.is_some())).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of these was compared by the package manager itself.
    #[test]
    fn unfinished_versions_have_their_own_notation_everywhere() {
        let all = |version: &str| {
            [
                Format::Deb,
                Format::Pacman,
                Format::Xbps,
                Format::Eopkg,
                Format::Gpkg,
                Format::Slackware,
                Format::Apk,
                Format::Pkg,
            ]
            .map(|format| notation(version, format))
            .join(" ")
        };
        assert_eq!(all("v1.4.0"), ["1.4.0"; 8].join(" "));
        assert_eq!(
            all("2.0.0-beta.1"),
            "2.0.0~beta.1 2.0.0beta1 2.0.0beta1 2.0.0_beta1 2.0.0_beta1 2.0.0_beta.1 2.0.0_beta1 2.0.0.beta1"
        );
        assert_eq!(
            all("2.0-alpha"),
            "2.0~alpha 2.0alpha 2.0alpha 2.0_alpha0 2.0_alpha 2.0_alpha 2.0_alpha 2.0.alpha"
        );
        assert_eq!(
            all("2.0-nightly.12.3"),
            "2.0~nightly.12.3 2.0pre12.3 2.0pre12.3 2.0_pre12.3 2.0_pre12_p3 2.0_nightly.12.3 2.0_pre12_p3 \
             2.0.pre12.3"
        );
        // Flutter counts builds like this.
        assert_eq!(
            all("1.4.0+12"),
            "1.4.0+12 1.4.0+12 1.4.0pl12 1.4.0_p12 1.4.0_p12 1.4.0+12 1.4.0_p12 1.4.0+12"
        );
        for version in ["2.0.0-beta.1", "2.0-alpha", "1.4.0+12"] {
            assert_eq!(notation(version, Format::Pisi), notation(version, Format::Eopkg));
        }
    }

    #[test]
    fn windows_has_limits() {
        for (version, expected) in [
            ("1.4", Some("1.4.0")),
            ("v2.0.0-beta.1", Some("2.0.0")),
            ("1.2.3.4", Some("1.2.3.4")),
            ("2026.12.24", Some("26.12.24")),
            ("1.300.0", None),
            ("1.0.20261224", None),
            ("300.1", None),
        ] {
            assert_eq!(windows(version).as_deref(), expected, "{version}");
        }
    }

    #[test]
    fn releases_grow_with_the_version() {
        let sorted =
            ["0.0.1", "0.9", "1.0.0-rc.1", "1.0.0", "1.4.0", "1.4.1", "1.10", "2.0-beta", "2", "2026.12.24"];
        assert!(sorted.windows(2).all(|pair| release(pair[0]) < release(pair[1])));
        assert_eq!(release("1.4.0"), 1_004_000);
        assert_eq!(release("0-alpha"), 1, "zero is no release");
    }
}
