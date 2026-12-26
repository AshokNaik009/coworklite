mod dates;
mod words;

pub use dates::{Period, periods, wrong_about_dates};

use cl_types::Result;
use regex::Regex;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use strsim::levenshtein;

fn normalize(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from_digit(c as u32 - 0x660, 10),
            '\u{06f0}'..='\u{06f9}' => char::from_digit(c as u32 - 0x6f0, 10),
            '٪' => Some('%'),
            '٫' => Some('.'),
            '٬' => Some(','),
            '\u{a0}' => Some(' '),
            '‐' | '‑' | '–' | '−' => Some('-'),
            '\u{200e}'
            | '\u{200f}'
            | '\u{061c}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | 'ـ' => None,
            _ => Some(c),
        })
        .collect()
}

fn name(s: &str, fold: bool) -> String {
    normalize(s)
        .chars()
        .filter(|c| !matches!(c, '\u{064b}'..='\u{0652}' | '\u{0670}'))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' if fold => 'ا',
            'ى' if fold => 'ي',
            'ة' if fold => 'ه',
            'ؤ' if fold => 'و',
            'ئ' if fold => 'ي',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn check_name(approved: &str, target: &str) -> Option<&'static str> {
    let exact = name(approved, false);
    if exact.is_empty() || format!(" {} ", name(target, false)).contains(&format!(" {exact} ")) {
        return None;
    }
    let folded = name(approved, true);
    let text = name(target, true);
    let words: Vec<_> = text.split_whitespace().collect();
    if words
        .windows(folded.split_whitespace().count().max(1))
        .any(|w| levenshtein(&w.join(" "), &folded) <= 2)
    {
        Some("NAME_VARIANT")
    } else {
        Some("NAME_MISSING")
    }
}

const MONTHS: [&str; 12] = [
    "january|يناير|كانون الثاني",
    "february|فبراير|شباط",
    "march|مارس|آذار",
    "april|أبريل|ابريل|نيسان",
    "may|مايو|أيار",
    "june|يونيو|حزيران",
    "july|يوليو|تموز",
    "august|أغسطس|آب",
    "september|سبتمبر|أيلول",
    "october|أكتوبر|تشرين الأول",
    "november|نوفمبر|تشرين الثاني",
    "december|ديسمبر|كانون الأول",
];

struct Fact {
    key: String,
    raw: String,
    ambiguous: bool,
    /// Set when the number may be written as a word in the other language.
    word: Option<Spelled>,
}

struct Spelled {
    value: u8,
    ordinal: bool,
}

/// Stands where "st", "nd", "rd" or "th" was.
const ORDINAL: char = '\u{e000}';

/// A small whole number that is not a price, a fraction, a time or a part of
/// a longer reference.
fn spelled(key: &str, before: &str, after: &str) -> Result<Option<Spelled>> {
    let Some(value) = key.parse::<u8>().ok().filter(|n| (1..100).contains(n)) else {
        return Ok(None);
    };
    let money = "aed|usd|eur|gbp|sar|qar|omr|kwd|bhd|inr|dhs?|dirhams?|dollars?|euros?|pounds?|riyals?|rials?|fils|cents?";
    let strict = Regex::new(&format!(r"(?:\b(?:{money})\.?\s*|[$€£]\s*|[/:.,+#-])$"))?
        .is_match(before)
        || Regex::new(&format!(
            r"^(?:\s*(?:{money}|hundred|thousand|million|billion|per cent|درهم|دراهم)\b|\s*[$€£%]|[/:.,-]\d)"
        ))?
        .is_match(after);
    Ok((!strict).then(|| Spelled {
        value,
        ordinal: after.starts_with(ORDINAL),
    }))
}

/// `words` asks which figures may be written as words, for one side only.
fn facts(text: &str, words: bool) -> Result<Vec<Fact>> {
    let mut s = normalize(text).to_lowercase();
    for (pattern, replacement) in [
        (r"</?\d+>", " "),
        (r"\b(aed|usd|eur|gbp|sar|dhs|dh)(\d)", "$1 $2"),
        (r"\b(\d+)(?:st|nd|rd|th)\b", "$1\u{e000}"),
    ] {
        s = Regex::new(pattern)?
            .replace_all(&s, replacement)
            .into_owned();
    }
    let months = MONTHS.join("|");
    let pattern = format!(
        r"(?P<id>\b784-?\d{{4}}-?\d{{7}}-?\d\b)|(?P<phone>\+[0-9](?:[ -]?[0-9]){{6,14}})|\b(?P<date>\d{{4}}-\d{{2}}-\d{{2}}|\d{{1,2}}/\d{{1,2}}/\d{{4}}|\d{{1,2}}\u{{e000}}? (?:{months}) \d{{4}}|(?:{months}) \d{{1,2}}\u{{e000}}?,? \d{{4}})\b|(?P<code>\b[a-z]+-?[0-9]+[a-z0-9-]*\b|\b[0-9]+[a-z]+[a-z0-9-]*\b)|(?P<num>[0-9]+(?:,[0-9]{{3}})*(?:\.[0-9]+)?)(?P<pct>\s*(?:%|percent\b|في المائة))?"
    );
    let re = Regex::new(&pattern)?;
    let mut result = Vec::new();
    for cap in re.captures_iter(&s) {
        let raw = cap[0].replace(ORDINAL, "");
        let mut ambiguous = false;
        let mut word = None;
        let key = if cap.name("id").is_some() || cap.name("phone").is_some() {
            raw.replace(['-', ' '], "")
        } else if cap.name("date").is_some() {
            let date = raw.replace(',', "");
            if date.contains('/') {
                let mut parts = date.split('/');
                let d = parts.next().ok_or("Missing day")?.parse::<u8>()?;
                let m = parts.next().ok_or("Missing month")?.parse::<u8>()?;
                ambiguous = d <= 12 && m <= 12 && d != m;
                format!("{}-{m:02}-{d:02}", parts.next().ok_or("Missing year")?)
            } else if date.contains('-') {
                date
            } else {
                let mut numeric = date
                    .split_whitespace()
                    .filter_map(|s| s.parse::<u16>().ok());
                let day = numeric.next().ok_or("Missing day")?;
                let year = numeric.next().ok_or("Missing year")?;
                let month = MONTHS
                    .iter()
                    .position(|m| m.split('|').any(|part| date.contains(part)))
                    .ok_or("Missing month")?
                    + 1;
                format!("{year}-{month:02}-{day:02}")
            }
        } else if let Some(num) = cap.name("num") {
            let number = Decimal::from_str_exact(&num.as_str().replace(',', ""))?.normalize();
            if cap.name("pct").is_some() {
                format!("{number}%")
            } else {
                let key = number.to_string();
                if words && num.as_str() == key {
                    word = spelled(&key, &s[..num.start()], &s[num.end()..])?;
                }
                key
            }
        } else {
            raw.to_uppercase()
        };
        result.push(Fact {
            key,
            raw,
            ambiguous,
            word,
        });
    }
    Ok(result)
}

/// Things a finished document should not contain, quoted as found.
pub fn leftovers(text: &str) -> Result<Vec<String>> {
    let unfinished = Regex::new(
        r"(?i)\{\{[^}]*\}\}|\[(?:insert|enter|add|name|date|amount|address|tb[acd]|xx+|\.\.+|_+)[^\]]{0,40}\]|_{4,}|\b(?:TBC|TBA|TBD|TODO|FIXME|XXX+)\b|lorem ipsum|\?\?+|#(?:REF!|DIV/0!|VALUE!|NAME\?|NUM!|N/A)",
    )?;
    Ok(unfinished
        .find_iter(text)
        .map(|m| m.as_str().to_string())
        .collect())
}

/// Use up one number word that says the same as this figure.
fn as_word(fact: &Fact, words: &mut Vec<words::Word>) -> bool {
    let Some(want) = &fact.word else { return false };
    // "5th" needs an ordinal. "Clause 5" and "5 days" may be either.
    let at = words
        .iter()
        .position(|w| w.value == want.value && (w.ordinal || !want.ordinal));
    at.map(|i| words.remove(i)).is_some()
}

/// Compare the figures, dates and codes of a text and its translation. A
/// small figure may be a word on the Arabic side; everything else must match
/// exactly.
pub fn check_segment(src: &str, tgt: &str) -> Result<Vec<Value>> {
    // Only the English side can have a figure that the other side spells out.
    let mut words = words::spare(src, tgt)?;
    let (from_words, to_words) = match words.is_empty() {
        true => (false, false),
        false => (words::is_arabic(tgt), words::is_arabic(src)),
    };
    let mut found = facts(tgt, to_words)?;
    let mut result = Vec::new();
    for expected in facts(src, from_words)? {
        if expected.ambiguous {
            result.push(
                json!({"rule":"DATE_AMBIGUOUS","expected":expected.raw,"severity":"warning"}),
            );
        }
        if let Some(i) = found.iter().position(|f| f.key == expected.key) {
            let f = found.remove(i);
            if f.raw != expected.raw
                && f.raw.contains('.')
                && expected.raw.contains('.')
                && f.raw.trim_end_matches('0') == expected.raw.trim_end_matches('0')
            {
                result.push(json!({"rule":"FACT_FORMAT","expected":expected.raw,"found":f.raw,"severity":"warning"}));
            }
        } else if !as_word(&expected, &mut words) {
            result.push(json!({"rule":"FACT_MISSING","expected":expected.raw,"severity":"error"}));
        }
    }
    for extra in found {
        if as_word(&extra, &mut words) {
            continue;
        }
        result.push(json!({"rule":"FACT_EXTRA","found":extra.raw,"severity":"error"}));
    }
    let tags = Regex::new(r"</?\d+>")?;
    if !tags
        .find_iter(src)
        .map(|m| m.as_str())
        .eq(tags.find_iter(tgt).map(|m| m.as_str()))
    {
        result.push(json!({"rule":"TAGS_BROKEN","severity":"warning"}));
    }
    if tgt.trim().is_empty() {
        result.push(json!({"rule":"UNTRANSLATED","severity":"error"}));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn required_facts() {
        let fixtures: Vec<Value> =
            serde_json::from_str(include_str!("../../../fixtures/check/facts.json")).unwrap();
        for case in fixtures {
            let results =
                check_segment(case["src"].as_str().unwrap(), case["tgt"].as_str().unwrap())
                    .unwrap();
            assert_eq!(
                json!(results.iter().map(|v| &v["rule"]).collect::<Vec<_>>()),
                case["expect"],
                "{case}"
            );
        }
    }
    #[test]
    fn approved_spelling() {
        let fixtures: Vec<Value> =
            serde_json::from_str(include_str!("../../../fixtures/check/names.json")).unwrap();
        for case in fixtures {
            let result = check_name("محمد أحمد علي", case["tgt"].as_str().unwrap());
            assert_eq!(
                json!(result.into_iter().collect::<Vec<_>>()),
                case["expect"],
                "{case}"
            );
        }
    }

    #[test]
    fn finds_unfinished_parts() {
        let found = leftovers("Rent {{rent}} from [insert date], see TBC and ____ #REF! [Annex A]");
        assert_eq!(
            found.unwrap(),
            ["{{rent}}", "[insert date]", "TBC", "____", "#REF!"]
        );
        assert!(leftovers("The rent is AED 5,000. Why?").unwrap().is_empty());
    }
}
