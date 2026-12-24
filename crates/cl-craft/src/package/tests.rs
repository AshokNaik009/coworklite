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

#[test]
fn keeps_links_without_opening_them_and_reports_a_lost_one() {
    let main = "word/document.xml";
    let body = (
        main,
        "<document><body><p><t>Write to us</t></p></body></document>",
    );
    let rels = |kind: &str, target: &str| {
        format!(
            r#"<Relationships><Relationship Id="r1" TargetMode="External" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/></Relationships>"#
        )
    };
    let path = "word/_rels/document.xml.rels";
    let mail = rels("hyperlink", "mailto:office@example.invalid");
    let before = snapshot(&archive(&[body, (path, &mail)]), main).unwrap();
    assert_eq!(before.links, ["mailto:office@example.invalid"]);
    let after = snapshot(&archive(&[body]), main).unwrap();
    assert_eq!(before.losses(&after), ["1 links"]);
    assert_eq!(before.changes(&after), ["links changed (1 -> 0)"]);
    assert!(after.losses(&before).is_empty());
    for kind in ["image", "oleObject", "externalLinkPath"] {
        let remote = rels(kind, "https://example.invalid/a.png");
        assert!(snapshot(&archive(&[body, (path, &remote)]), main).is_err());
    }
}

#[test]
fn shared_formulas_equal_their_expanded_form() {
    let main = "xl/workbook.xml";
    let sheet = "xl/worksheets/sheet1.xml";
    let book = |cells: &str| {
        let data = format!("<worksheet>{cells}</worksheet>");
        snapshot(&archive(&[(main, "<workbook/>"), (sheet, &data)]), main).unwrap()
    };
    let shared = book(
        r#"<c r="C2"><f t="shared" ref="C2:C3" si="0">B2*$D$1+SUM(A$1:A2)</f></c><c r="C3"><f t="shared" si="0"/></c>"#,
    );
    let plain =
        book(r#"<c r="C2"><f>B2*$D$1+SUM(A$1:A2)</f></c><c r="C3"><f>B3*$D$1+SUM(A$1:A3)</f></c>"#);
    assert!(shared.changes(&plain).is_empty());
    assert_eq!(
        shift_formula(r#"IF('Q1 A1'!Z9="A1",LOG10(A1),Rates!B2)"#, 1, 1),
        r#"IF('Q1 A1'!AA10="A1",LOG10(B2),Rates!C3)"#
    );
}
