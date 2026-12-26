//! Start and end dates, compared in code. Only whole dates that can be read
//! one way are used, and only when the wording joins them as a period.

use crate::{MONTHS, normalize};
use cl_types::Result;
use regex::Regex;

type Date = (u16, u8, u8);

/// A start date and an end date that one sentence gives together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period {
    /// The dates as written.
    pub start: String,
    pub end: String,
    from: Date,
    to: Date,
}

impl Period {
    /// What is wrong, or nothing when the end is after the start.
    pub fn problem(&self) -> Option<String> {
        let (start, end) = (&self.start, &self.end);
        match self.to.cmp(&self.from) {
            std::cmp::Ordering::Less => Some(format!(
                "the end date {end} is before the start date {start}"
            )),
            std::cmp::Ordering::Equal => Some(format!(
                "the end date {end} is the same day as the start date {start}"
            )),
            std::cmp::Ordering::Greater => None,
        }
    }
}

fn clean(text: &str) -> Result<String> {
    let text: String = normalize(text)
        .chars()
        .filter(|c| !matches!(c, '\u{064b}'..='\u{0652}' | '\u{0670}'))
        .collect();
    Ok(Regex::new(r"</?\d+>")?.replace_all(&text, "").into_owned())
}

/// A pattern for one written date, without any named groups.
fn date_pattern() -> String {
    let short = "jan|feb|mar|apr|jun|jul|aug|sept|sep|oct|nov|dec";
    let months = format!("{}|{short}", MONTHS.join("|"));
    format!(
        r"\b(?:\d{{4}}-\d{{2}}-\d{{2}}|\d{{1,2}}/\d{{1,2}}/\d{{4}}|\d{{1,2}}(?:st|nd|rd|th)?(?: of)?[ -](?:{months})\.?,?[ -]\d{{4}}|(?:{months})\.? \d{{1,2}}(?:st|nd|rd|th)?,? \d{{4}})\b"
    )
}

/// The date, or nothing if it does not exist or can be read two ways.
fn read(raw: &str) -> Option<Date> {
    let raw = raw.to_lowercase();
    let numbers: Vec<u16> = raw
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect();
    let (year, month, day) = match numbers[..] {
        [d, m, y] if raw.contains('/') => {
            if d <= 12 && m <= 12 && d != m {
                return None;
            }
            (y, m, d)
        }
        [y, m, d] => (y, m, d),
        [d, y] => {
            let is = |part: &str| {
                raw.split(|c: char| c.is_ascii_digit() || matches!(c, '-' | '.' | ','))
                    .any(|w| {
                        let w = w.trim();
                        let w = w.rsplit_once("of ").map_or(w, |(_, w)| w);
                        ["", "st ", "nd ", "rd ", "th "]
                            .iter()
                            .any(|s| w.strip_prefix(s) == Some(part))
                    })
            };
            let month = MONTHS.iter().position(|names| {
                names.split('|').enumerate().any(|(i, name)| {
                    is(name)
                        || i == 0
                            && (is(name.get(..3).unwrap_or(name))
                                || name == "september" && is("sept"))
                })
            })?;
            (y, u16::try_from(month).ok()? + 1, d)
        }
        _ => return None,
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if day == 0 || day > last {
        return None;
    }
    Some((year, u8::try_from(month).ok()?, u8::try_from(day).ok()?))
}

/// Start and end dates that the text joins as one period, in reading order.
/// Dates that merely stand near each other are left alone, and so is a
/// sentence about a date being moved from one day to another.
pub fn periods(text: &str) -> Result<Vec<Period>> {
    let text = clean(text)?;
    // Two whole dates have at least ten digits.
    if text.chars().filter(char::is_ascii_digit).count() < 10 {
        return Ok(Vec::new());
    }
    let date = date_pattern();
    let fill = r"(?:[\s:,]|\b(?:on|from|date|is|of|as|the|and including|monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b)*";
    let start = r"\b(?:start(?:s|ed|ing)?|commenc(?:e|es|ed|ing|ement)|begin(?:s|ning)?|began|effective|valid|runs?|running|from)\b";
    let end = r"\b(?:end(?:s|ed|ing)?|expir(?:e|es|ed|ing|y)|terminat(?:e|es|ed|ing|ion)|finish(?:es|ed|ing)?)\b";
    let to = r"(?:\b(?:up to|to|until|till|through)\b|-|—)";
    let ar_fill = r"(?:[\s:،]|\b(?:في|من|بتاريخ|تاريخ|يوم|هو)\b)*";
    let patterns = [
        format!(
            r"(?i){start}{fill}(?P<a>{date})(?:[\s,;]|\b(?:and|it|will|shall|inclusive)\b)*(?:{to}|{end}){fill}(?P<b>{date})"
        ),
        format!(r"(?i)\bbetween{fill}(?P<a>{date})\s+and\s+(?P<b>{date})"),
        format!(
            r"(?:\bمن|\bو?(?:يبدأ|تبدأ|يبدا|تبدا|يسري|تسري)|\b(?:اعتبارا|ابتداء|بدءا)|\bتاريخ البد(?:ء|اية)){ar_fill}(?P<a>{date})[\s،؛]*(?:\bو?(?:إلى|الى|حتى|لغاية)\b|\bو?(?:ينتهي|تنتهي)\b|\bو?تاريخ (?:الانتهاء|النهاية)\b){ar_fill}(?P<b>{date})"
        ),
    ];
    let moved = Regex::new(
        r"(?i)\b(?:mov|chang|reschedul|postpon|shift|revis|correct|amend|adjust|advanc|shorten|cut|brought|bring|instead|not\b|never\b)|نقل|تغيير|تغير|تعديل|عدل|تأجيل|تقديم|تصحيح|بدلا|ليس",
    )?;
    let mut found = Vec::new();
    for pattern in patterns {
        for cap in Regex::new(&pattern)?.captures_iter(&text) {
            let (Some(all), Some(a), Some(b)) = (cap.get(0), cap.name("a"), cap.name("b")) else {
                continue;
            };
            let stops = ['.', '\n', ';', '!', '?', '؟', '؛'];
            let before = text[..all.start()].rsplit(stops).next().unwrap_or_default();
            let after = text[all.end()..].split(stops).next().unwrap_or_default();
            if moved.is_match(before) || moved.is_match(after) {
                continue;
            }
            if let (Some(from), Some(to)) = (read(a.as_str()), read(b.as_str())) {
                let period = Period {
                    start: a.as_str().into(),
                    end: b.as_str().into(),
                    from,
                    to,
                };
                found.push((a.start(), period));
            }
        }
    }
    found.sort_by_key(|(at, _)| *at);
    found.dedup_by_key(|(at, _)| *at);
    Ok(found.into_iter().map(|(_, period)| period).collect())
}

/// Whether a remark says a period has no length or ends before it starts,
/// although the dates it is about are in order. Other remarks about dates,
/// such as a stated length that does not fit, are not judged here.
pub fn wrong_about_dates(remark: &str, periods: &[Period]) -> Result<bool> {
    let remark = clean(remark)?;
    let end = r"\b(?:end|ends|ended|ending|expir\w*|terminat\w*|finish\w*)\b";
    let start = r"\b(?:start|starts|started|starting|commenc\w*|begin|begins|beginning)\b";
    let claim = Regex::new(&format!(
        r"(?i)\b(?:zero|0|no|nil|negative)[- ](?:length|duration|days?|term|period|time)\b|{end}.*\b(?:before|earlier than|precedes?|prior to)\b.*{start}|{start}.*\b(?:after|later than)\b.*{end}|(?:{start}.*{end}|{end}.*{start}).*\b(?:same|identical|equal)\b|\bsame\b.*(?:{start}.*{end}|{end}.*{start})|مدة صفر|مدته صفر|مدتها صفر|ينتهي قبل|تنتهي قبل|(?:الانتهاء|النهاية) (?:يسبق|قبل)"
    ))?;
    if periods.is_empty() || !claim.is_match(&remark) {
        return Ok(false);
    }
    let dates: Vec<_> = Regex::new(&format!("(?i){}", date_pattern()))?
        .find_iter(&remark)
        .map(|m| read(m.as_str()))
        .collect();
    let (good, bad): (Vec<_>, Vec<_>) = periods.iter().partition(|p| p.problem().is_none());
    if dates.is_empty() {
        return Ok(bad.is_empty());
    }
    let has = |list: &[&Period], d: Date| list.iter().any(|p| p.from == d || p.to == d);
    // Two dates must be the two ends of one period, not of two.
    let known = dates
        .iter()
        .all(|d| d.is_some_and(|d| has(&good, d) && !has(&bad, d)));
    let one = good
        .iter()
        .any(|p| dates.iter().all(|d| *d == Some(p.from) || *d == Some(p.to)));
    Ok(known && one)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn date_order() {
        let fixtures: Vec<Value> =
            serde_json::from_str(include_str!("../../../fixtures/check/dates.json")).unwrap();
        for case in fixtures {
            let found: Vec<_> = periods(case["text"].as_str().unwrap())
                .unwrap()
                .iter()
                .map(|p| match p.problem() {
                    None => "fine",
                    Some(s) if s.contains("same day") => "same",
                    Some(_) => "before",
                })
                .collect();
            assert_eq!(json!(found), case["expect"], "{case}");
        }
    }

    #[test]
    fn says_which_dates_are_wrong() {
        let found = periods("It runs from 5 May 2027 to 1st March 2027.").unwrap();
        assert_eq!(
            found[0].problem().unwrap(),
            "the end date 1st March 2027 is before the start date 5 May 2027"
        );
    }

    #[test]
    fn only_refuted_remarks_are_wrong() {
        let good = periods("It starts on 1 January 2027 and ends on 31 December 2027.").unwrap();
        for remark in [
            "- \"starts on 1 January 2027 and ends on 31 December 2027\" is a zero-duration contract.",
            "- The end date (2027-12-31) is before the start date.",
            "- The start and end dates are the same.",
            "- The contract has zero duration.",
        ] {
            assert!(wrong_about_dates(remark, &good).unwrap(), "{remark}");
            assert!(!wrong_about_dates(remark, &[]).unwrap(), "{remark}");
        }
        for remark in [
            "- The term is called six months, but 1 January 2027 to 31 December 2027 is a year.",
            "- The end date 1 March 2026 is before the start date 1 January 2027.",
            "- The deposit is AED 5,000 in one place and AED 6,000 in another.",
            "- The notice period is not stated.",
        ] {
            assert!(!wrong_about_dates(remark, &good).unwrap(), "{remark}");
        }
        let mixed = periods(
            "It starts on 1 January 2027 and ends on 31 December 2027. Parking is from 5 May 2027 to 1 May 2027.",
        )
        .unwrap();
        assert!(!wrong_about_dates("- The end date is before the start date.", &mixed).unwrap());
        assert!(
            !wrong_about_dates("- 5 May 2027 to 1 May 2027 has zero duration.", &mixed).unwrap()
        );
        assert!(
            wrong_about_dates(
                "- 1 January 2027 to 31 December 2027 has zero duration.",
                &mixed
            )
            .unwrap()
        );
    }
}
