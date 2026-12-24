use super::*;
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

fn archive(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(text.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn compares_text_across_runs_and_detects_missing_header_without_logging_it() {
    let main = "word/document.xml";
    let before = snapshot(
        &archive(&[
            (
                main,
                "<body><p><r><t>one</t></r><r><t> two</t></r></p></body>",
            ),
            ("word/header1.xml", "<hdr><p><t>confidential</t></p></hdr>"),
        ]),
        main,
    )
    .unwrap();
    let after = snapshot(
        &archive(&[(main, "<body><p><t>one two</t></p></body>")]),
        main,
    )
    .unwrap();
    assert_eq!(before.changes(&after), ["part 2: missing"]);
}

#[test]
fn compares_formula_by_address_and_resolves_shared_strings() {
    let main = "xl/workbook.xml";
    let sheet = "xl/worksheets/sheet1.xml";
    let before = snapshot(
        &archive(&[
            (main, "<workbook/>"),
            ("xl/sharedStrings.xml", "<sst><si><t>rent</t></si></sst>"),
            (
                sheet,
                r#"<worksheet><c r="A1" t="s"><v>0</v></c><c r="B1"><f>2+2</f></c></worksheet>"#,
            ),
        ]),
        main,
    )
    .unwrap();
    let after = snapshot(&archive(&[
        (main, "<workbook/>"),
        (sheet, r#"<worksheet><c r="A1" t="inlineStr"><is><t>rent</t></is></c><c r="C1"><f>2+2</f></c></worksheet>"#),
    ]), main).unwrap();
    assert_eq!(before.changes(&after), ["part 2: formulas changed"]);
}

#[test]
fn rejects_remote_targets_and_active_content_before_open() {
    let main = "ppt/presentation.xml";
    for entry in [
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships><Relationship TargetMode="External" Target="https://example.invalid/x"/></Relationships>"#,
        ),
        ("ppt/vbaProject.bin", "not a macro"),
        ("../outside", "out of bounds"),
    ] {
        assert!(snapshot(&archive(&[(main, "<presentation/>"), entry]), main).is_err());
    }
}
