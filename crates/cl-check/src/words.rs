//! Small whole numbers written as words, so "5th day" can be matched with
//! "اليوم الخامس". Only 1 to 99 are read. A word that is part of a larger
//! number, a fraction, a percentage or a price is never used.

use crate::name;
use cl_types::Result;
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Word {
    pub value: u8,
    pub ordinal: bool,
    pub cardinal: bool,
}

// Spellings as `name(_, true)` folds them.
const ORDINALS: [&str; 10] = [
    "اول|اولي|اولا",
    "ثاني|ثانيه|ثان|ثانيا",
    "ثالث|ثالثه|ثالثا",
    "رابع|رابعه|رابعا",
    "خامس|خامسه|خامسا",
    "سادس|سادسه|سادسا",
    "سابع|سابعه|سابعا",
    "ثامن|ثامنه|ثامنا",
    "تاسع|تاسعه|تاسعا",
    "عاشر|عاشره|عاشرا",
];
const CARDINALS: [&str; 10] = [
    "واحد|واحده|واحدا",
    "اثنان|اثنين|اثنتان|اثنتين",
    "ثلاث|ثلاثه|ثلاثا",
    "اربع|اربعه|اربعا",
    "خمس|خمسه|خمسا",
    "ست|سته|ستا",
    "سبع|سبعه|سبعا",
    "ثمان|ثماني|ثمانيه|ثمانيا",
    "تسع|تسعه|تسعا",
    "عشر|عشره|عشرا",
];
const TENS: [&str; 8] = [
    "عشرون|عشرين",
    "ثلاثون|ثلاثين",
    "اربعون|اربعين",
    "خمسون|خمسين",
    "ستون|ستين",
    "سبعون|سبعين",
    "ثمانون|ثمانين",
    "تسعون|تسعين",
];
const LARGE: &str =
    "مايه|ميه|مايتان|مايتين|ميتان|ميتين|الف|الاف|الفا|الفان|الفين|مليون|ملايين|مليونا|مليار|مليارات";
const PRICE: &str = "درهم|دراهم|درهما|دولار|دولارات|دولارا|ريال|ريالات|ريالا|يورو|جنيه|جنيهات|جنيها|دينار|دنانير|دينارا|فلس|فلوس|فلسا";

fn place(list: &[&str], word: &str) -> Option<u8> {
    list.iter()
        .position(|w| w.split('|').any(|w| w == word))
        .and_then(|i| u8::try_from(i + 1).ok())
}

fn is(list: &str, word: &str) -> bool {
    list.split('|').any(|w| w == word)
}

/// The word itself and without its joined "and", "in", "for" or "the".
fn bare(word: &str) -> Vec<&str> {
    let mut forms = vec![word];
    for prefixes in [&["و", "ف"][..], &["ب", "ل", "ك"], &["ال", "ل"]] {
        for form in forms.clone() {
            forms.extend(prefixes.iter().filter_map(|p| form.strip_prefix(p)));
        }
    }
    forms
}

fn arabic(text: &str) -> Vec<Word> {
    let text = name(text, true);
    let words: Vec<&str> = text.split(' ').collect();
    let any = |i: usize, list: &str| {
        words
            .get(i)
            .is_some_and(|w| bare(w).iter().any(|w| is(list, w)))
    };
    let find = |i: usize, list: &[&str]| {
        words
            .get(i)
            .and_then(|w| bare(w).iter().find_map(|w| place(list, w)))
    };
    let mut found = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let at = i;
        i += 1;
        // Monday and Sunday look like numbers.
        if matches!(words[at], "الاثنين" | "الاحد") {
            continue;
        }
        let first = any(at, "حادي|حاديه");
        let eleven = any(at, "احد|احدي");
        let two = any(at, "اثنا|اثني|اثنتا|اثنتي");
        let ordinal = if first { Some(1) } else { find(at, &ORDINALS) };
        let unit = ordinal.or(if eleven {
            Some(1)
        } else if two {
            Some(2)
        } else {
            find(at, &CARDINALS)
        });
        let word = if let Some(unit) = unit.filter(|u| *u < 10) {
            let teen = words
                .get(at + 1)
                .is_some_and(|w| matches!(*w, "عشر" | "عشره"));
            let tens = words
                .get(at + 1)
                .filter(|w| w.starts_with('و'))
                .and_then(|_| find(at + 1, &TENS));
            let value = if teen {
                Some(unit + 10)
            } else if let Some(tens) = tens {
                Some(unit + (tens + 1) * 10)
            } else if first || eleven || two {
                None
            } else {
                Some(unit)
            };
            if teen || tens.is_some() {
                i += 1;
            }
            value.map(|value| Word {
                value,
                ordinal: ordinal.is_some(),
                cardinal: ordinal.is_none(),
            })
        } else if unit.is_some() {
            Some(Word {
                value: 10,
                ordinal: ordinal.is_some(),
                cardinal: ordinal.is_none(),
            })
        } else {
            // The tens have one form for "thirty" and "thirtieth".
            find(at, &TENS).map(|tens| Word {
                value: (tens + 1) * 10,
                ordinal: true,
                cardinal: true,
            })
        };
        let Some(word) = word else { continue };
        let before = at.checked_sub(1);
        let month = before.is_some_and(|b| any(b, "كانون|تشرين|ربيع|جمادي"));
        let larger = any(i, LARGE)
            || any(i, PRICE)
            || any(i, "فاصله|بالمايه|بالميه")
            || any(i, "في|بعد") && any(i + 1, LARGE)
            || (i..i + 2).any(|n| any(n, "نصف|ربع|ثلث|ثلثان|ثلثين"))
            || before.is_some_and(|b| any(b, LARGE) || any(b, "فاصله"));
        if !month && !larger {
            found.push(word);
        }
    }
    found
}

const ENGLISH: [&str; 20] = [
    "|first",
    "two|second",
    "three|third",
    "four|fourth",
    "five|fifth",
    "six|sixth",
    "seven|seventh",
    "eight|eighth",
    "nine|ninth",
    "ten|tenth",
    "eleven|eleventh",
    "twelve|twelfth",
    "thirteen|thirteenth",
    "fourteen|fourteenth",
    "fifteen|fifteenth",
    "sixteen|sixteenth",
    "seventeen|seventeenth",
    "eighteen|eighteenth",
    "nineteen|nineteenth",
    "twenty|twentieth",
];
const ENGLISH_TENS: [&str; 8] = [
    "twenty|twentieth",
    "thirty|thirtieth",
    "forty|fortieth",
    "fifty|fiftieth",
    "sixty|sixtieth",
    "seventy|seventieth",
    "eighty|eightieth",
    "ninety|ninetieth",
];

/// Numbers the English text itself writes as words. "one" is left out
/// because it is rarely a number, and so is a word that repeats a figure,
/// as in "30 (thirty) days".
fn english(text: &str) -> Result<Vec<(u8, bool)>> {
    let text = Regex::new(r"\d+\s*\(\s*[a-z -]+\)|[a-z-]+\s*\(\s*\d+\s*\)")?
        .replace_all(&text.to_lowercase(), " ")
        .into_owned();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let mut found = Vec::new();
    let mut i = 0;
    while let Some(word) = words.get(i) {
        i += 1;
        let ordinal = |w: &str| w.ends_with("th") || is("first|second|third", w);
        if let Some(tens) = place(&ENGLISH_TENS, word) {
            let tens = (tens + 1) * 10;
            let unit = words.get(i).and_then(|w| {
                let unit = if *w == "one" {
                    Some(1)
                } else {
                    place(&ENGLISH[..9], w)
                };
                unit.map(|u| (u, ordinal(w)))
            });
            if let Some((unit, ordinal)) = unit {
                i += 1;
                found.push((tens + unit, ordinal));
            } else {
                found.push((tens, ordinal(word)));
            }
        } else if let Some(value) = place(&ENGLISH, word) {
            found.push((value, ordinal(word)));
        }
    }
    Ok(found)
}

pub(crate) fn is_arabic(text: &str) -> bool {
    let arabic = text
        .chars()
        .filter(|c| matches!(c, '\u{0600}'..='\u{06ff}') && c.is_alphabetic())
        .count();
    arabic > text.chars().filter(char::is_ascii_alphabetic).count()
}

/// The Arabic number words that may stand for a figure in the English text.
/// Empty unless one text is Arabic and the other is not. A word the English
/// also writes as a word already has its partner and is taken out.
pub(crate) fn spare(from: &str, to: &str) -> Result<Vec<Word>> {
    let (ar, en) = match (is_arabic(from), is_arabic(to)) {
        (true, false) => (from, to),
        (false, true) => (to, from),
        _ => return Ok(Vec::new()),
    };
    let mut words = arabic(ar);
    if words.is_empty() {
        return Ok(words);
    }
    for (value, ordinal) in english(en)? {
        if let Some(i) = words
            .iter()
            .position(|w| w.value == value && if ordinal { w.ordinal } else { w.cardinal })
        {
            words.remove(i);
        }
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<u8> {
        arabic(text).iter().map(|w| w.value).collect()
    }

    #[test]
    fn ordinals_to_31_in_both_genders() {
        let men = "أول ثاني ثالث رابع خامس سادس سابع ثامن تاسع عاشر";
        let women = "أولى ثانية ثالثة رابعة خامسة سادسة سابعة ثامنة تاسعة عاشرة";
        for (list, ten, eleven) in [(men, "عشر", "حادي"), (women, "عشرة", "حادية")]
        {
            let units: Vec<&str> = list.split(' ').collect();
            for n in 1..=31_u8 {
                let unit = |k: u8| match k {
                    1 => eleven,
                    _ => units[usize::from(k) - 1],
                };
                let forms = match n {
                    1..=10 => {
                        let w = units[usize::from(n) - 1];
                        vec![w.to_string(), format!("ال{w}"), format!("لل{w}")]
                    }
                    11..=19 => {
                        let w = unit(n - 10);
                        vec![format!("{w} {ten}"), format!("ال{w} {ten}")]
                    }
                    20 => vec!["العشرون".into(), "العشرين".into()],
                    30 => vec!["الثلاثون".into(), "الثلاثين".into()],
                    _ => {
                        let w = unit(n % 10);
                        let t = if n > 30 { "ثلاث" } else { "عشر" };
                        vec![format!("{w} و{t}ون"), format!("ال{w} وال{t}ين")]
                    }
                };
                for form in forms {
                    let found = arabic(&format!("في اليوم {form} من الشهر"));
                    assert_eq!(found.len(), 1, "{form}");
                    assert!(found[0].value == n && found[0].ordinal, "{n} {form}");
                }
            }
        }
    }

    #[test]
    fn reads_whole_numbers_only() {
        assert_eq!(read("خمسة وعشرين يوماً"), [25]);
        assert_eq!(read("أحد عشر يوماً واثنتا عشرة غرفة"), [11, 12]);
        assert_eq!(read("تسعين يوماً وثلاثة أشهر"), [90, 3]);
        for text in [
            "خمسة آلاف درهم",
            "خمسة دراهم",
            "خمسة في المائة",
            "خمسة بالمئة",
            "مائة وخمسة أيام",
            "خمسة أيام ونصف",
            "يوم الاثنين",
            "يوم الأحد",
            "يوم الخميس",
            "كانون الثاني",
        ] {
            assert!(read(text).is_empty(), "{text}");
        }
    }
}
