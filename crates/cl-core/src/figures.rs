//! Figures about a workbook, worked out in code. A small model reads the wrong
//! row and adds badly, so it gets these to quote and its answer is checked.
use cl_craft::actions::Item;
use cl_types::Result;
use regex::Regex;
use std::collections::BTreeMap;

struct Cell {
    row: String,
    column: String,
    value: f64,
}

/// One block of rows under a header row, with a label at the start of each row.
struct Table {
    name: String,
    columns: Vec<String>,
    rows: Vec<String>,
    cells: Vec<Cell>,
}

pub struct Figures {
    tables: Vec<Table>,
}

const TOTALS: [&str; 8] = [
    "total",
    "grand total",
    "subtotal",
    "sum",
    "average",
    "الإجمالي",
    "المجموع",
    "المتوسط",
];

fn is_total(label: &str) -> bool {
    let label = label.to_lowercase();
    TOTALS.iter().any(|t| {
        label == *t || label.starts_with(&format!("{t} ")) || label.ends_with(&format!(" {t}"))
    })
}

/// Years, dates, numbers of things and rates are not amounts to add up.
fn adds_up(column: &str) -> bool {
    let column = column.to_lowercase();
    !column.split(|c: char| !c.is_alphanumeric()).any(|w| {
        [
            "year",
            "date",
            "no",
            "number",
            "id",
            "code",
            "ref",
            "reference",
            "phone",
            "rate",
            "percent",
            "average",
            "price",
            "age",
            "month",
            "day",
        ]
        .contains(&w)
    }) && !column.contains(['%', '#'])
}

fn show(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn mentions(text: &str, label: &str) -> bool {
    let label = label.to_lowercase();
    !label.is_empty()
        && text.match_indices(&label).any(|(i, found)| {
            let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
            edge(text[..i].chars().next_back()) && edge(text[i + found.len()..].chars().next())
        })
}

impl Figures {
    pub fn new(items: &[Item]) -> Self {
        type Heads = BTreeMap<(usize, String), String>;
        type Grid<'a> = BTreeMap<u32, BTreeMap<(usize, String), &'a Item>>;
        let mut sheets: Vec<(String, Grid<'_>)> = Vec::new();
        for item in items {
            let Some((sheet, cell)) = item.id.rsplit_once('!') else {
                continue;
            };
            let split = cell
                .find(|c: char| c.is_ascii_digit())
                .unwrap_or(cell.len());
            let (column, row) = cell.split_at(split);
            let Ok(row) = row.parse::<u32>() else {
                continue;
            };
            if sheets.last().is_none_or(|(name, _)| name != sheet) {
                sheets.push((sheet.to_string(), Grid::new()));
            }
            if let Some((_, grid)) = sheets.last_mut() {
                grid.entry(row)
                    .or_default()
                    .insert((column.len(), column.to_string()), item);
            }
        }
        let mut tables = Vec::new();
        for (name, grid) in sheets {
            let mut table: Option<(Heads, Table)> = None;
            let mut last = 0;
            for (row, cells) in grid {
                let number = |i: &Item| i.kind != "text" && i.shows().parse::<f64>().is_ok();
                let words = cells.values().filter(|i| !number(i)).count();
                if row != last + 1 {
                    tables.extend(table.take().map(|t| t.1));
                }
                last = row;
                if words == cells.len() && words > 1 && table.is_none() {
                    let heads: BTreeMap<_, _> = cells
                        .iter()
                        .map(|(at, i)| (at.clone(), i.shows().trim().to_string()))
                        .collect();
                    table = Some((
                        heads,
                        Table {
                            name: name.clone(),
                            columns: Vec::new(),
                            rows: Vec::new(),
                            cells: Vec::new(),
                        },
                    ));
                    continue;
                }
                let Some((heads, table)) = &mut table else {
                    continue;
                };
                let Some(label) = cells.values().find(|i| !number(i)) else {
                    continue;
                };
                let label = label.shows().trim().to_string();
                table.rows.push(label.clone());
                for (at, item) in &cells {
                    let (Some(head), Ok(value)) = (heads.get(at), item.shows().parse::<f64>())
                    else {
                        continue;
                    };
                    if item.kind == "text" || !value.is_finite() {
                        continue;
                    }
                    if !table.columns.contains(head) {
                        table.columns.push(head.clone());
                    }
                    table.cells.push(Cell {
                        row: label.clone(),
                        column: head.clone(),
                        value,
                    });
                }
            }
            tables.extend(table.map(|t| t.1));
        }
        // Two rows or columns with one name cannot be told apart in words.
        tables.retain(|t| {
            let unique = |list: &[String]| {
                let mut list: Vec<_> = list.iter().map(|l| l.to_lowercase()).collect();
                let all = list.len();
                list.sort();
                list.dedup();
                list.len() == all
            };
            !t.cells.is_empty() && unique(&t.rows) && unique(&t.columns)
        });
        Self { tables }
    }

    /// Rankings and totals for the model to quote. The same for every request.
    pub fn facts(&self) -> String {
        const ROOM: usize = 4000;
        let mut out = String::new();
        let mut add = |line: String| {
            if out.len() + line.len() < ROOM {
                out.push_str(&line);
                out.push('\n');
            }
        };
        let rank = |mut list: Vec<(&str, f64)>| {
            list.sort_by(|a, b| b.1.total_cmp(&a.1));
            let shown = list.len().min(10);
            let mut text = list[..shown]
                .iter()
                .map(|(l, v)| format!("{l} {}", show(*v)))
                .collect::<Vec<_>>()
                .join(", ");
            if let (true, Some((l, v))) = (list.len() > shown, list.last()) {
                text.push_str(&format!(", … lowest {l} {}", show(*v)));
            }
            text
        };
        for table in &self.tables {
            let name = &table.name;
            // Total columns and rows answer most questions, so they come first.
            let mut columns: Vec<_> = table.columns.iter().collect();
            columns.sort_by_key(|c| !is_total(c));
            for row in table.rows.iter().filter(|r| is_total(r)) {
                let list: Vec<_> = table
                    .cells
                    .iter()
                    .filter(|c| c.row == *row && !is_total(&c.column))
                    .map(|c| (c.column.as_str(), c.value))
                    .collect();
                if list.len() > 1 {
                    add(format!(
                        "{name}, row {row}, columns from highest to lowest: {}",
                        rank(list)
                    ));
                }
            }
            for column in columns {
                let list: Vec<_> = table
                    .cells
                    .iter()
                    .filter(|c| c.column == *column && !is_total(&c.row))
                    .map(|c| (c.row.as_str(), c.value))
                    .collect();
                if list.len() < 2 {
                    continue;
                }
                let sum = if adds_up(column) {
                    format!(". Sum {}", show(list.iter().map(|c| c.1).sum()))
                } else {
                    String::new()
                };
                add(format!(
                    "{name}, column {column}, from highest to lowest: {}{sum}",
                    rank(list)
                ));
            }
        }
        out
    }

    /// Sums of the rows a request names, such as "Rent and Travel together".
    pub fn sums(&self, request: &str) -> String {
        let request = request.to_lowercase();
        let mut out = Vec::new();
        for table in &self.tables {
            let named: Vec<_> = table
                .rows
                .iter()
                .filter(|r| !is_total(r) && mentions(&request, r))
                .collect();
            if named.len() < 2 {
                continue;
            }
            let labels: Vec<_> = named.iter().map(|r| r.as_str()).collect();
            for column in table.columns.iter().filter(|c| adds_up(c)) {
                let values: Vec<_> = table
                    .cells
                    .iter()
                    .filter(|c| c.column == *column && named.contains(&&c.row))
                    .map(|c| c.value)
                    .collect();
                if values.len() == named.len() {
                    out.push(format!(
                        "{}, column {column}: {} = {}",
                        table.name,
                        labels.join(" + "),
                        show(values.iter().sum())
                    ));
                }
            }
        }
        out.truncate(20);
        out.join("\n")
    }

    /// A figure given to the wrong row or column, as (figure, what was named).
    pub fn misplaced(&self, answer: &str) -> Result<Option<(String, String)>> {
        let number = Regex::new(r"\d+(?:[,٬]\d{3})*(?:\.\d+)?")?;
        let clause = Regex::new(r"[;:]\s|,\s|\s(?:and|while|but|followed by)\s")?;
        let sentence = Regex::new(r"[.!?؟](?:\s|$)|\n")?;
        let answer = answer.to_lowercase();
        let parts = sentence.split(&answer).flat_map(|whole| {
            // "Q1 and Q2 come to 5 and 6": names wait for their figures.
            let mut waiting = String::new();
            let mut parts = Vec::new();
            for part in clause.split(whole) {
                let joined = format!("{waiting} {part}");
                let figures = number
                    .find_iter(part)
                    .any(|m| !part[..m.start()].ends_with(char::is_alphanumeric));
                waiting = if figures {
                    String::new()
                } else {
                    joined.clone()
                };
                parts.push((whole, joined));
            }
            parts
        });
        for (whole, part) in parts {
            for table in &self.tables {
                let names = |text: &str| -> Vec<&String> {
                    table
                        .rows
                        .iter()
                        .chain(&table.columns)
                        .filter(|l| !is_total(l) && mentions(text, l))
                        .collect()
                };
                // "Q3, with a total of 500" names Q3 before the comma.
                let here = names(&part);
                let nearby = here.is_empty();
                let named = if nearby { names(whole) } else { here };
                // With several names nearby, whose figure it is stays unclear.
                if named.is_empty() || (nearby && named.len() > 1) {
                    continue;
                }
                for found in number.find_iter(&part) {
                    let Ok(value) = found.as_str().replace([',', '٬'], "").parse::<f64>() else {
                        continue;
                    };
                    // Of several rows or several columns, one is enough.
                    let among = |list: &[String], own: &String| {
                        let mut mine = named.iter().filter(|l| list.contains(l)).peekable();
                        mine.peek().is_none() || mine.any(|l| *l == own)
                    };
                    let fits = |c: &Cell| {
                        (among(&table.rows, &c.row) && among(&table.columns, &c.column))
                            || (is_total(&c.row) && is_total(&c.column))
                    };
                    let holders: Vec<_> = table
                        .cells
                        .iter()
                        .filter(|c| (c.value - value).abs() < 0.005)
                        .collect();
                    // Small counts and sums over several cells are not one cell.
                    if value > 12.0 && !holders.is_empty() && !holders.iter().any(|c| fits(c)) {
                        let named: Vec<_> = named.iter().map(|l| l.as_str()).collect();
                        return Ok(Some((found.as_str().to_string(), named.join(", "))));
                    }
                }
            }
        }
        Ok(None)
    }
}
