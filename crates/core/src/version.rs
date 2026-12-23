//! Comparing version numbers the way people expect: `1.10` is newer than `1.9`, `2.0-beta` older than `2.0`.

use std::cmp::Ordering;

pub fn compare(a: &str, b: &str) -> Ordering {
    let (a_main, a_pre) = split(a);
    let (b_main, b_pre) = split(b);
    numbers(a_main).cmp(&numbers(b_main)).then_with(|| match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => pre_release(a, b),
    })
}

/// Separates `1.2.3-beta.1+build` into `1.2.3` and `beta.1`; build details do not count.
fn split(v: &str) -> (&str, Option<&str>) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split('+').next().unwrap_or(v);
    match v.split_once('-') {
        Some((main, pre)) => (main, Some(pre)),
        None => (v, None),
    }
}

/// `1.2` and `1.2.0` are the same version, so trailing zeros are dropped.
fn numbers(v: &str) -> Vec<u64> {
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>();
    let mut n: Vec<u64> = v.split('.').map(|s| digits(s).parse().unwrap_or(0)).collect();
    while n.last() == Some(&0) {
        n.pop();
    }
    n
}

fn pre_release(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.split('.'), b.split('.'));
    loop {
        let order = match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(x), Some(y)) => match (x.parse::<u64>(), y.parse::<u64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                (Ok(_), Err(_)) => Ordering::Less,
                (Err(_), Ok(_)) => Ordering::Greater,
                (Err(_), Err(_)) => x.cmp(y),
            },
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_versions() {
        let sorted =
            ["0.9", "1.0-alpha", "1.0-alpha.2", "1.0-alpha.10", "1.0-beta", "1.0", "1.9", "1.10", "2"];
        for (i, a) in sorted.iter().enumerate() {
            for (j, b) in sorted.iter().enumerate() {
                assert_eq!(compare(a, b), i.cmp(&j), "{a} <> {b}");
            }
        }
    }

    #[test]
    fn ignores_harmless_differences() {
        for (a, b) in [("1.0", "1.0.0"), ("v1.2", "1.2"), ("1.0+7", "1.0+9")] {
            assert_eq!(compare(a, b), Ordering::Equal, "{a} = {b}");
        }
    }
}
