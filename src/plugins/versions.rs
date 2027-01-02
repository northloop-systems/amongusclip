//! Rules for versions, as in the `depends` of Fabric's mods for Minecraft, which
//! https://wiki.fabricmc.net/documentation:fabric_mod_json_spec describes.
use serde_json::Value;
use std::cmp::Ordering;

/// Numbers, and what follows a `-`, which comes before the version without it.
#[derive(Clone, Debug)]
struct Version { numbers: Vec<u64>, early: Option<String> }

fn parse(text: &str) -> Option<Version> {
    // What a build is called makes no difference.
    let text = text.split_once('+').map_or(text, |parts| parts.0);
    let (numbers, early) = text.split_once('-').map_or((text, None), |(numbers, early)| (numbers, Some(early)));
    let plain = |early: &&str| early.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b));
    if early.is_some_and(|early| !plain(&early)) { return None; }
    Some(Version { numbers: numbers.split('.').map(number).collect::<Option<_>>()?, early: early.map(String::from) })
}
fn number(text: &str) -> Option<u64> { if text.bytes().all(|b| b.is_ascii_digit()) { text.parse().ok() } else { None } }

impl Version {
    fn part(&self, at: usize) -> u64 { self.numbers.get(at).copied().unwrap_or(0) }
    /// The first version after all that have the same numbers up to this one.
    fn next(&self, at: usize) -> Self {
        let mut numbers: Vec<_> = (0..=at).map(|i| self.part(i)).collect();
        numbers[at] = numbers[at].saturating_add(1);
        Self { numbers, early: Some(String::new()) }
    }
    fn compare(&self, other: &Self) -> Ordering {
        let most = self.numbers.len().max(other.numbers.len());
        // 1.0 is the same as 1.
        let numbers = (0..most).map(|i| self.part(i).cmp(&other.part(i))).find(|order| order.is_ne()).unwrap_or(Ordering::Equal);
        numbers.then_with(|| match (&self.early, &other.early) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => early(a, b),
        })
    }
}
/// Compare what follows the `-`: part by part, and numbers come before words.
fn early(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.split('.').filter(|part| !part.is_empty()), b.split('.').filter(|part| !part.is_empty()));
    loop {
        let order = match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, _) => Ordering::Less,
            (_, None) => Ordering::Greater,
            (Some(a), Some(b)) => match (number(a), number(b)) { (Some(a), Some(b)) => a.cmp(&b), (Some(_), None) => Ordering::Less, (None, Some(_)) => Ordering::Greater, (None, None) => a.cmp(b) },
        };
        if order.is_ne() { return order; }
    }
}

/// One condition, such as `>=1.2`. None if it is not understood.
fn meets(have: &Version, rule: &str) -> Option<bool> {
    if rule == "*" { return Some(true); }
    let (sign, rest) = [">=", "<=", ">", "<", "=", "^", "~"].into_iter().find_map(|sign| Some((sign, rule.strip_prefix(sign)?))).unwrap_or(("=", rule));
    // 1.2.x
    let any = |part: &str| matches!(part, "x" | "X" | "*");
    if rest.split('.').any(any) {
        let known: Vec<_> = rest.split('.').take_while(|part| !any(part)).collect();
        if sign != "=" || !rest.split('.').skip(known.len()).all(any) { return None; }
        if known.is_empty() { return Some(true); }
        let from = parse(&known.join("."))?;
        if from.early.is_some() { return None; }
        return Some(have.compare(&from).is_ge() && have.compare(&from.next(known.len() - 1)).is_lt());
    }
    let than = parse(rest)?;
    let order = have.compare(&than);
    Some(match sign {
        ">=" => order.is_ge(),
        "<=" => order.is_le(),
        ">" => order.is_gt(),
        "<" => order.is_lt(),
        "^" => order.is_ge() && have.compare(&than.next(0)).is_lt(),
        "~" => order.is_ge() && have.compare(&than.next(1)).is_lt(),
        _ => order.is_eq(),
    })
}

/// A rule from plugin.json: a text whose conditions all count, or a list of which one is enough.
/// Gives the rule in words if this version does not fit, and an Err if the rule is not understood.
pub fn check(have: Option<&str>, rule: &Value) -> Result<Option<String>, ()> {
    let one = std::slice::from_ref(rule);
    let rules = rule.as_array().map_or(one, |all| &all[..]);
    // Without a version there is nothing to compare, but mistakes still count.
    let version = have.and_then(parse);
    let other = parse("0").ok_or(())?;
    // A plugin may call its versions what it likes. Then only `*` fits.
    let odd = have.filter(|_| version.is_none());
    if rules.is_empty() { return Err(()); }
    let (mut fits, mut words) = (false, Vec::new());
    for rule in rules {
        let rule = rule.as_str().ok_or(())?;
        if rule.trim().is_empty() { return Err(()); }
        let mut all = true;
        for condition in rule.split_whitespace() {
            let fits = meets(version.as_ref().unwrap_or(&other), condition).ok_or(())?;
            all &= if odd.is_some() { condition == "*" } else { fits };
        }
        fits |= all;
        words.push(rule.split_whitespace().map(said).collect::<Vec<_>>().join(" and "));
    }
    Ok(if fits || have.is_none() { None } else { Some(words.join(" or ")) })
}
/// A condition for people who do not know these signs.
fn said(rule: &str) -> String {
    if let Some(least) = rule.strip_prefix(">=") { return format!("{least} or newer"); }
    if let Some(most) = rule.strip_prefix("<=") { return format!("{most} or older"); }
    if let Some(than) = rule.strip_prefix('>') { return format!("newer than {than}"); }
    if let Some(than) = rule.strip_prefix('<') { return format!("older than {}", than.trim_end_matches('-')); }
    if let Some(from) = rule.strip_prefix(['^', '~']) {
        if let Some(from_version) = parse(from) {
            let to = from_version.next(usize::from(rule.starts_with('~'))).numbers.iter().map(u64::to_string).collect::<Vec<_>>().join(".");
            return format!("{from} or newer and older than {to}");
        }
    }
    rule.trim_start_matches('=').into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rules_are_as_in_fabric() {
        for (rule, good, bad) in [
            ("*", "0 1.2 99.9", ""),
            ("1.2.3", "1.2.3", "1.2.2 1.2.4 1.2"),
            ("=1.2", "1.2 1.2.0", "1.2.1"),
            (">=1.2.3", "1.2.3 1.2.10 2", "1.2.2 1.1.9 1.2.3-beta"),
            (">1.2", "1.2.1 1.10", "1.2 1.2.0 1.1"),
            ("<=1.2", "1.2 1.1.9 1.2-rc.1", "1.2.1"),
            ("<1.2", "1.1.99 1.2-beta", "1.2"),
            ("<1.2-", "1.1.99", "1.2-beta 1.2"),
            ("^1.2.3", "1.2.3 1.9", "1.2.2 2.0 2.0-beta"),
            ("^0.5", "0.5 0.9", "0.4 1.0"),
            ("~1.2.3", "1.2.3 1.2.99", "1.2.2 1.3 1.3-beta"),
            ("~1", "1.0.5", "1.1"),
            ("1.2.x", "1.2 1.2.7", "1.1.9 1.3 1.3-beta"),
            ("1.x", "1.0 1.99", "0.9 2"),
            ("1.*", "1.5", "2"),
            ("x", "7", ""),
            (">=2026.1 <2026.12", "2026.1.5 2026.11", "2025.9 2026.12 2026.12.1"),
            (">1.0-beta.2", "1.0-beta.10 1.0-rc 1.0", "1.0-beta.2 1.0-beta.1 1.0-alpha 1.0-3"),
        ] {
            for (versions, fits) in [(good, true), (bad, false)] {
                for version in versions.split_whitespace() { assert_eq!(check(Some(version), &json!(rule)).map(|problem| problem.is_none()), Ok(fits), "{version} for {rule}"); }
            }
        }
        assert_eq!(check(Some("3"), &json!(["1", ">=3"])), Ok(None));
        assert_eq!(check(Some("latest"), &json!("*")), Ok(None));
        assert!(check(Some("latest"), &json!(">=0")).unwrap().is_some());
    }

    #[test]
    fn mistakes_are_found_even_without_a_version() {
        for rule in [json!(""), json!(" "), json!([]), json!(5), json!(["1", 5]), json!("new"), json!(">="), json!(">= 1.2"), json!("1..2"), json!(">1.x"), json!("1.x.2"), json!("-1"), json!("=>1"), json!("1.2+build")] {
            let good = rule == "1.2+build";
            for version in [None, Some("1")] { assert_eq!(check(version, &rule).is_ok(), good, "{rule}"); }
        }
    }

    #[test]
    fn rules_are_said_in_words() {
        let said = |rule: Value| check(Some("0.1"), &rule).unwrap().unwrap();
        assert_eq!(said(json!(">=0.5.13")), "0.5.13 or newer");
        assert_eq!(said(json!(["1.0", ">=2 <3-"])), "1.0 or 2 or newer and older than 3");
        assert_eq!(said(json!("~1.2.3")), "1.2.3 or newer and older than 1.3");
        assert_eq!(said(json!("^1.2")), "1.2 or newer and older than 2");
        assert_eq!(said(json!("1.2.x")), "1.2.x");
    }
}
