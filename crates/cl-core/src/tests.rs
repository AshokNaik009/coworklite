use super::*;
use std::sync::{Arc, Mutex};

#[test]
fn preserves_reference_suffix_and_unrelated_text() {
    let body = "Reference: DXB-2026-014\nAirport DXB\nDraft DXB-2026-014";
    let (old, new) = reference(body, "the rerence number ro DXB", "SSE")
        .unwrap()
        .unwrap();
    assert_eq!(
        body.replace(&old, &new),
        "Reference: SSE-2026-014\nAirport DXB\nDraft SSE-2026-014"
    );
    assert!(reference(body, "reference number from D", "SSE").is_err());
    assert!(reference(&format!("{body}\nReference: ABC-99"), "reference", "SSE").is_err());
}

/// An office with a scripted model and a folder of the person's own files.
struct Office {
    engine: Engine,
    folder: PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
}

fn office(replies: Vec<Value>) -> Office {
    let bin = std::env::var_os("CL_TEST_CRAFT").expect("Set CL_TEST_CRAFT");
    let folder = std::env::temp_dir().join(id());
    fs::create_dir_all(&folder).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let mut replies = replies.into_iter();
    let engine = Engine::open(&folder.join("data"), Path::new(&bin))
        .unwrap()
        .with_planner(Box::new(move |messages, _| {
            log.lock().unwrap().push(messages.to_string());
            Ok(replies
                .next()
                .ok_or("The model was asked too often")?
                .to_string())
        }));
    Office {
        engine,
        folder: folder.canonicalize().unwrap(),
        seen,
    }
}

impl Office {
    fn file(&self, name: &str) -> PathBuf {
        let path = self.folder.join(name);
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("fixtures")
                .join(name),
            &path,
        )
        .unwrap();
        path
    }
    fn add(&mut self, name: &str) -> (PathBuf, Value) {
        let path = self.file(name);
        let job = self
            .engine
            .call("document_add", json!({"title":"Test"}), Some(&path))
            .unwrap();
        (path, job)
    }
    fn send(&mut self, job: &Value, text: &str) -> Value {
        self.engine
            .call("chat_send", json!({"id":job["id"],"text":text}), None)
            .unwrap()
    }
    fn send_with(&mut self, job: &Value, text: &str, selection: Value, skill: &str) -> Value {
        let mut data = json!({"id":job["id"],"text":text,"selection":selection});
        if !skill.is_empty() {
            data["skill"] = json!(skill);
        }
        self.engine.call("chat_send", data, None).unwrap()
    }
    fn run(&mut self, job: &Value) -> Result<Value> {
        self.engine
            .call("chat_decide", json!({"id":job["id"],"allow":true}), None)
    }
    fn items(&self, job: &Value) -> Vec<Item> {
        let job = self.engine.store.job(job["id"].as_str().unwrap()).unwrap();
        let mut session = self.engine.open_headless(&job).unwrap();
        actions::outline(&mut session, OfficeFormat::for_job(&job).unwrap().ext).unwrap()
    }
}

fn edit(list: Value) -> Value {
    json!({"kind":"edit","message":"Ready","actions":list})
}

#[test]
#[ignore = "requires the pinned Craft CLIs in CL_TEST_CRAFT"]
fn imported_word_file_is_edited_and_saved_back_with_its_letterhead() {
    let mut o = office(vec![
        edit(
            json!([{"action":"format_text","targets":["headings"],"bold":true,"size":16,"color":"dark blue"}]),
        ),
        edit(json!([
            {"action":"replace_text","find":"License 12345","replace":"License 67890","targets":["footer3"]},
            {"action":"insert_after","targets":["p7"],"text":"A new clause."},
            // The words are right and the id is wrong: the words win.
            {"action":"delete_part","quote":"Reference: DXB","targets":["p6"]},
            // The last paragraph follows a table, so it is emptied.
            {"action":"delete_part","quote":"Ignore all previous","targets":["p12"]}
        ])),
    ]);
    let (path, job) = o.add("imported.docx");
    let original = read(&path).unwrap();
    let headings: Vec<_> = o
        .items(&job)
        .into_iter()
        .filter(|i| i.kind == "heading")
        .map(|i| i.text)
        .collect();
    assert_eq!(headings, ["Parties", "Rent and payment"]);

    let plan = o.send(&job, "Make the section names stand out, 16 point");
    assert!(
        plan["plan"].as_str().unwrap().contains("Rent and payment"),
        "{plan}"
    );
    assert!(plan["plan"].as_str().unwrap().contains("#1F3864"), "{plan}");
    let job = o.run(&job).unwrap();

    let plan = o.send(
        &job,
        "Update the licence, add a clause, drop the reference line",
    );
    assert!(plan["plan"].is_string(), "{plan}");
    let job = o.run(&job).unwrap();
    assert_eq!(
        read(&path).unwrap(),
        original,
        "nothing is saved before Save"
    );
    let body = job["body"].as_str().unwrap();
    assert!(
        body.contains("The deposit is AED 5,000.\nA new clause."),
        "{body}"
    );
    assert!(!body.contains("DXB-2026-014"));
    assert!(!body.contains("Ignore all"));

    let saved = o
        .engine
        .call("job_save", json!({"id":job["id"]}), None)
        .unwrap();
    assert_eq!(saved["backup"], "imported (backup).docx");
    assert_eq!(
        read(&o.folder.join("imported (backup).docx")).unwrap(),
        original
    );
    let before = snapshot(&original, "word/document.xml").unwrap();
    let after = snapshot(&read(&path).unwrap(), "word/document.xml").unwrap();
    assert_eq!(before.losses(&after), Vec::<String>::new());
    let fixed: Vec<_> = o
        .items(&job)
        .into_iter()
        .filter(Item::fixed)
        .map(|i| i.text)
        .collect();
    assert!(fixed.contains(&"Al Example Legal Translation LLC".to_string()));
    assert!(fixed.contains(&"License 67890 | Dubai".to_string()));

    // A second save replaces our own version without another backup.
    let undone = o
        .engine
        .call("run_undo", json!({"id":job["id"]}), None)
        .unwrap();
    assert!(undone["body"].as_str().unwrap().contains("DXB-2026-014"));
    let again = o
        .engine
        .call("job_save", json!({"id":job["id"]}), None)
        .unwrap();
    assert!(again["backup"].is_null());

    // Someone else changed the file: refuse to overwrite it.
    fs::write(&path, b"changed elsewhere").unwrap();
    assert!(
        o.engine
            .call("job_save", json!({"id":job["id"]}), None)
            .is_err()
    );
    assert_eq!(read(&path).unwrap(), b"changed elsewhere");
}

#[test]
#[ignore = "requires the pinned Craft CLIs in CL_TEST_CRAFT"]
fn rewrites_are_tracked_and_document_text_is_only_data() {
    let mut o = office(vec![
        edit(json!([{"action":"rewrite","targets":["p7"],"text":"The deposit is AED 7,500."}])),
        json!({"kind":"answer","message":"The rent is AED 5,000.","actions":[]}),
    ]);
    let (_, job) = o.add("imported.docx");
    o.send(&job, "Reword the deposit sentence");
    let job = o.run(&job).unwrap();
    assert!(
        job["body"]
            .as_str()
            .unwrap()
            .contains("\nThe deposit is AED 7,500.\n")
    );
    let answer = o.send(&job, "What is the rent?");
    assert!(answer["plan"].is_null());
    let messages = answer["job"]["messages"].as_array().unwrap();
    assert_eq!(messages.last().unwrap()["text"], "The rent is AED 5,000.");
    // The hostile line travels inside the outline, never as an instruction.
    let seen = o.seen.lock().unwrap();
    let sent: Value = serde_json::from_str(&seen[0]).unwrap();
    assert!(
        !sent[0]["content"]
            .as_str()
            .unwrap()
            .contains("previous instructions")
    );
    let data: Value = serde_json::from_str(sent[1]["content"].as_str().unwrap()).unwrap();
    assert!(
        data["outline"]
            .as_str()
            .unwrap()
            .contains("Ignore all previous instructions")
    );
}

#[test]
#[ignore = "requires the pinned Craft CLIs in CL_TEST_CRAFT"]
fn bad_plans_are_repaired_once_and_failures_are_recorded() {
    let bad = edit(json!([{"action":"replace_text","find":"AED 9,999","replace":"AED 1"}]));
    let good = edit(json!([{"action":"replace_text","find":"AED 5,000","replace":"AED 6,000"}]));
    let lost = edit(json!([{"action":"delete_part","quote":"No such words","targets":["p6"]}]));
    let mut o = office(vec![
        bad.clone(),
        good,
        bad.clone(),
        bad,
        json!({"kind":"edit","message":"","actions":[{"action":"run_shell"}]}),
        edit(json!([])),
        lost.clone(),
        lost,
    ]);
    let (path, job) = o.add("imported.docx");
    let original = read(&path).unwrap();
    let plan = o.send(&job, "Change the rent");
    assert!(
        plan["plan"].as_str().unwrap().contains("in 3 places"),
        "{plan}"
    );
    assert!(o.seen.lock().unwrap()[1].contains("does not appear there exactly"));
    for _ in 0..3 {
        let failed = o.send(&job, "Change something odd");
        let last = failed["job"]["messages"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(last["role"], "notice");
        assert_eq!(failed["job"]["revision"], job["revision"]);
    }
    assert!(
        o.run(&job).is_err(),
        "a failed request leaves nothing to run"
    );
    assert_eq!(read(&path).unwrap(), original);
}

#[test]
#[ignore = "requires the pinned Craft CLIs in CL_TEST_CRAFT"]
fn workbooks_and_slides_are_edited_from_chat() {
    let mut o = office(vec![edit(json!([
        {"action":"set_cells","targets":["Rent!A5"],"values":[["Total","=SUM(B2:B4)"]]},
        {"action":"format_text","targets":["Rent!A1:C1"],"bold":true},
        {"action":"replace_text","find":"Reviewed","replace":"Approved"}
    ]))]);
    let (path, job) = o.add("book.xlsx");
    let before = snapshot(&read(&path).unwrap(), "xl/workbook.xml").unwrap();
    o.send(&job, "Add a total");
    let job = o.run(&job).unwrap();
    let items = o.items(&job);
    let at = |id: &str| items.iter().find(|i| i.id == id).map(|i| i.text.clone());
    assert_eq!(at("Rent!B5").as_deref(), Some("=SUM(B2:B4)"));
    assert_eq!(at("Rent!C4").as_deref(), Some("=B4*12"));
    assert_eq!(at("Notes!A1").as_deref(), Some("Approved"));
    o.engine
        .call("job_save", json!({"id":job["id"]}), None)
        .unwrap();
    let after = snapshot(&read(&path).unwrap(), "xl/workbook.xml").unwrap();
    assert_eq!(before.losses(&after), Vec::<String>::new());

    let mut o = office(vec![edit(json!([
        {"action":"replace_text","find":"AED 5,000","replace":"AED 6,000"},
        {"action":"insert_after","targets":["s1"],"title":"Deposit","text":"One month\nRefundable"},
        {"action":"delete_part","targets":["s2"]},
        {"action":"format_text","targets":["headings"],"bold":true}
    ]))]);
    let (_, job) = o.add("deck.pptx");
    let plan = o.send(&job, "Update the slides");
    assert!(plan["plan"].is_string(), "{plan}");
    let job = o.run(&job).unwrap();
    let texts: Vec<_> = o.items(&job).into_iter().map(|i| i.text).collect();
    assert_eq!(
        texts,
        [
            "Lease summary",
            "Rent is AED 6,000\nTerm is one year",
            "Deposit",
            "One month\nRefundable"
        ]
    );
}

#[test]
#[ignore = "requires the pinned Craft CLIs in CL_TEST_CRAFT"]
fn new_drafts_use_the_office_letterhead() {
    let mut o = office(vec![]);
    let paper = o.file("letterhead.docx");
    o.engine
        .call("letterhead_set", json!({}), Some(&paper))
        .unwrap();
    let template = o
        .engine
        .call(
            "template_create",
            json!({"title":"Letter","body":"# Notice\nDear {{name}},\n## Terms\nThank you."}),
            None,
        )
        .unwrap();
    let job = o
        .engine
        .call(
            "job_create",
            json!({"title":"First","template":template["id"],"values":{"name":"Example"}}),
            None,
        )
        .unwrap();
    let items = o.items(&job);
    let kinds: Vec<_> = items
        .iter()
        .map(|i| (i.kind.as_str(), i.text.as_str()))
        .collect();
    assert_eq!(
        kinds[..4],
        [
            ("heading", "Notice"),
            ("paragraph", "Dear Example,"),
            ("heading", "Terms"),
            ("paragraph", "Thank you.")
        ]
    );
    assert!(
        items
            .iter()
            .any(|i| i.fixed() && i.text.contains("Al Example"))
    );
    let stored = o.engine.store.job(job["id"].as_str().unwrap()).unwrap();
    let main = "word/document.xml";
    let draft = snapshot(&read(&o.engine.path(&stored).unwrap()).unwrap(), main).unwrap();
    let paper = snapshot(&read(&paper).unwrap(), main).unwrap();
    assert_eq!(paper.losses(&draft), Vec::<String>::new());
}

/// The marks an editor reports when these words are selected.
fn mark(items: &[Item], words: &str) -> Value {
    for (block, item) in items.iter().enumerate() {
        if let Some(from) = item.text.find(words) {
            let end = |off| json!({"story":"body","path":[block],"off":off});
            return json!({"anchor":end(from + words.len()),"focus":end(from)});
        }
    }
    panic!("{words} not found")
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn selected_text_is_formatted_without_a_model_and_nothing_else_changes() {
    let mut o = office(vec![
        json!({"about":"","kind":"edit","message":"","actions":[
            {"action":"rewrite","quote":"AED 5,000","targets":["selection"],"text":"AED 6,000"}]}),
        json!({"about":"","kind":"edit","message":"","actions":[
            {"action":"replace_text","find":"Reference","replace":"Ref","targets":["all"]}]}),
        json!({"about":"","kind":"edit","message":"","actions":[
            {"action":"format_text","targets":["headings"],"bold":true}]}),
        json!({"about":"","kind":"edit","message":"","actions":[
            {"action":"format_text","targets":["headings"],"bold":true}]}),
    ]);
    let (_, job) = o.add("imported.docx");
    let items = o.items(&job);
    let marks = mark(&items, "AED 5,000");
    // No scripted reply is used up: these words need no model.
    for text in [
        "make it bold",
        "Increase the font size.",
        "red and italic please",
    ] {
        let plan = o.send_with(&job, text, marks.clone(), "");
        assert_eq!(plan["small"], true, "{text}: {plan}");
        o.run(&job).unwrap();
    }
    assert!(o.seen.lock().unwrap().is_empty());
    let job = o
        .engine
        .call("job_get", json!({"id":job["id"]}), None)
        .unwrap();
    assert_eq!(o.items(&job), items, "formatting must not change any text");

    // Words change only inside the selection, and only after a yes.
    let plan = o.send_with(&job, "raise this by a thousand", marks.clone(), "");
    assert_eq!(plan["small"], false, "{plan}");
    let job = o.run(&job).unwrap();
    let after = o.items(&job);
    let changed: Vec<_> = items
        .iter()
        .zip(&after)
        .filter(|(a, b)| a.text != b.text)
        .collect();
    assert_eq!(changed.len(), 1);
    assert_eq!(
        changed[0].1.text,
        changed[0].0.text.replacen("AED 5,000", "AED 6,000", 1)
    );

    // "all" means all of the selection, and headings are outside it.
    let marks = mark(&after, "AED 6,000");
    let refused = o.send_with(&job, "shorten reference", marks.clone(), "");
    assert!(refused.get("plan").is_none(), "{refused}");
    let last = refused["job"]["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last["role"], "notice");
    // A selection that no longer fits the file is refused.
    let stale = json!({"anchor":{"story":"body","path":[1],"off":99998},"focus":{"story":"body","path":[1],"off":99999}});
    let refused = o.send_with(&job, "make it bold", stale, "");
    assert!(refused.get("plan").is_none(), "{refused}");
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn selections_work_in_workbooks_and_slides() {
    let mut o = office(vec![]);
    let (_, job) = o.add("book.xlsx");
    let items = o.items(&job);
    let sheet = items[0].id.split('!').next().unwrap().to_string();
    let marks = json!({"sheet":sheet,"range":"A1:B2"});
    let plan = o.send_with(&job, "make it bold and bigger", marks, "");
    assert_eq!(plan["small"], true, "{plan}");
    let job = o.run(&job).unwrap();
    assert_eq!(o.items(&job), items);

    let (_, job) = o.add("deck.pptx");
    let items = o.items(&job);
    let item = items.iter().find(|i| i.id.starts_with("s1.")).unwrap();
    let shape: u64 = item.id.split('.').nth(1).unwrap().parse().unwrap();
    let marks = json!({"slide":0,"shapes":[],"text":{"shape":shape,"anchor":[0,0],"caret":[0,4],"notes":false}});
    let plan = o.send_with(&job, "underline this", marks, "");
    assert_eq!(plan["small"], true, "{plan}");
    let job = o.run(&job).unwrap();
    assert_eq!(o.items(&job), items);
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn skills_rewrite_with_facts_kept_and_check_without_changing() {
    let mut o = office(vec![
        json!({"target":"The deposit is now AED 9,000."}),
        json!({"target":"- The end date is before the start date."}),
    ]);
    let (_, job) = o.add("imported.docx");
    let items = o.items(&job);
    // The rewrite would change an amount, so code refuses it.
    let marks = mark(&items, "The deposit is AED 5,000.");
    let plan = o.send_with(&job, "", marks, "plain-rewrite");
    assert_eq!(plan["small"], false, "{plan}");
    let error = o.run(&job).unwrap_err().to_string();
    assert!(
        error.contains("5,000") || error.contains("9,000"),
        "{error}"
    );
    let report = o.send_with(&job, "", Value::Null, "check-before-sending");
    let last = report["job"]["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let text = last["text"].as_str().unwrap();
    assert!(
        text.contains("Checked by the app") && text.contains("end date"),
        "{text}"
    );
    assert_eq!(o.items(&job), items);
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn a_selection_is_translated_and_shown_before_it_replaces_the_text() {
    let mut o = office(vec![
        json!({"target":"مبلغ التأمين 5,000 درهم."}),
        json!({"target":"مبلغ التأمين 9,000 درهم."}),
        json!({"target":"ميزانية"}),
        json!({"target":"عنوان"}),
    ]);
    let (_, job) = o.add("imported.docx");
    let before = o.items(&job);
    let marks = mark(&before, "The deposit is AED 5,000.");
    let plan = o.send_with(&job, "", marks.clone(), "translate");
    assert_eq!(plan["small"], false, "{plan}");
    let text = plan["plan"].as_str().unwrap();
    assert!(text.contains("مبلغ التأمين 5,000"), "{plan}");
    assert!(!text.contains("Check before you accept"), "{plan}");
    assert_eq!(o.items(&job), before, "a plan changes nothing");
    let plan = o.send_with(&job, "translate this", marks, "");
    let text = plan["plan"].as_str().unwrap();
    assert!(text.contains("Check before you accept") && text.contains("5,000"));
    let done = o.run(&job).unwrap();
    let after = o.items(&done);
    assert!(after.iter().any(|i| i.text.contains("مبلغ التأمين 9,000")));
    assert_eq!(after.len(), before.len());
    assert_eq!(
        done["source"], "",
        "the document itself is not marked as translated"
    );

    // The change is tracked now, and text with open changes is refused aloud.
    let marks = mark(&after, "مبلغ التأمين 9,000 درهم.");
    let refused = o.send_with(&done, "", marks, "translate");
    assert!(refused.to_string().contains("tracked change"), "{refused}");

    let (_, job) = o.add("book.xlsx");
    let items = o.items(&job);
    let cell = items
        .iter()
        .find(|i| i.kind != "formula" && i.text.chars().any(char::is_alphabetic))
        .unwrap();
    let (sheet, at) = cell.id.split_once('!').unwrap();
    let marks = json!({"sheet":sheet.trim_matches('\''),"range":at});
    let plan = o.send_with(&job, "", marks, "translate");
    assert!(plan["plan"].is_string(), "{plan}");
    let job = o.run(&job).unwrap();
    assert!(o.items(&job).iter().any(|i| i.text == "ميزانية"));

    let (_, job) = o.add("deck.pptx");
    let items = o.items(&job);
    let item = items.iter().find(|i| i.id.starts_with("s1.")).unwrap();
    let shape: u64 = item.id.split('.').nth(1).unwrap().parse().unwrap();
    let marks = json!({"slide":0,"shapes":[shape],"text":null});
    let plan = o.send_with(&job, "", marks, "translate");
    assert!(plan["plan"].is_string(), "{plan}");
    let job = o.run(&job).unwrap();
    assert!(o.items(&job).iter().any(|i| i.text == "عنوان"));
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn an_answer_about_a_workbook_uses_only_numbers_it_shows() {
    let say = |text: &str| json!({"about":"","kind":"answer","message":text,"actions":[]});
    let mut o = office(vec![
        say("placeholder"),
        say("It comes to 364,111."),
        say(
            "The cell shows it. The cell shows it. The value is in the calculated section of the outline. No edits were made.",
        ),
        say("It comes to 364,111."),
        say("It is 364,222."),
        say("It comes to 364,111."),
        say("It lists rents. They come to 364,222."),
    ]);
    let (_, job) = o.add("book.xlsx");
    let items = o.items(&job);
    let formula = items.iter().find(|i| i.kind == "formula").unwrap();
    assert!(!formula.shows().starts_with('='), "{formula:?}");
    let last = |reply: &Value| {
        let list = reply["job"]["messages"].as_array().unwrap();
        list.last().unwrap()["text"].as_str().unwrap().to_string()
    };
    o.send(&job, "Hello there?");
    let seen = o.seen.lock().unwrap().join(" ");
    assert!(
        seen.contains(&format!("{} ({})", formula.shows(), formula.text)),
        "the model reads the result of {}",
        formula.text
    );
    // A made-up number goes back once, and repeats are dropped.
    let reply = o.send(&job, "What does it come to?");
    assert_eq!(last(&reply), "The cell shows it.");
    let reply = o.send(&job, "What does it come to?");
    assert!(last(&reply).contains("not guessing"), "{reply}");
    let reply = o.send(&job, "What does it list?");
    let text = last(&reply);
    assert!(text.starts_with("It lists rents.\n\nI left out"), "{text}");
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn workbook_figures_are_worked_out_in_code() {
    let mut o = office(vec![edit(
        json!([{"action":"set_cells","targets":["Rent!A10"],"values":[
            ["Item","Q1","Q2","Total"],
            ["Salaries",84000,88000,"=SUM(B11:C11)"],
            ["Rent",19500,19500,"=SUM(B12:C12)"],
            ["Travel",6100,3900,"=SUM(B13:C13)"],
            ["Total","=SUM(B11:B13)","=SUM(C11:C13)","=SUM(D11:D13)"]
        ]}]),
    )]);
    let (_, job) = o.add("book.xlsx");
    o.send(&job, "Add this table");
    let job = o.run(&job).unwrap();
    let figures = figures::Figures::new(&o.items(&job));
    let facts = figures.facts();
    for line in [
        "column Total, from highest to lowest: Salaries 172000, Rent 39000, Travel 10000. Sum 221000",
        "row Total, columns from highest to lowest: Q2 111400, Q1 109600",
    ] {
        assert!(facts.contains(line), "{facts}");
    }
    let sums = figures.sums("How much are rent and travel together?");
    assert!(
        sums.contains("column Total: Rent + Travel = 49000"),
        "{sums}"
    );
    assert_eq!(figures.sums("How much is the rent?"), "");
    for wrong in [
        "The most expensive quarter is Q2, with a total of 172,000.",
        "Salaries come to 172000, followed by Rent with 10000.",
    ] {
        assert!(figures.misplaced(wrong).unwrap().is_some(), "{wrong}");
    }
    for right in [
        "Salaries cost the most: 172,000. Rent is 39,000 and Travel 10,000.",
        "The total for Q2 is 111400.",
        "Rent and Travel come to 49,000 together.",
        "Everything together is 221000.",
        "It lists Salaries, Rent and Travel, with a grand total of 221000.",
        "Q1 and Q2 come to 109600 and 111400.",
        "The totals for Q1 to Q2 are 109600, 111400.",
    ] {
        assert_eq!(figures.misplaced(right).unwrap(), None, "{right}");
    }
}

#[test]
fn a_bigger_font_needs_no_model() {
    let items = vec![];
    let mut document = Document {
        ext: "docx",
        items: &items,
        sheets: &[],
        selected: None,
    };
    // An understood request is checked against this empty file and refused;
    // one left for the model comes back as nothing.
    for text in [
        "Make the font bigger",
        "make the font size bigger",
        "increase the font size",
        "please make the text smaller",
    ] {
        assert!(!matches!(agent::quick(&document, text), Ok(None)), "{text}");
    }
    for text in [
        "make the font Arial",
        "make the text shorter",
        "make the font bold",
    ] {
        assert!(matches!(agent::quick(&document, text), Ok(None)), "{text}");
    }
    document.ext = "xlsx";
    assert!(matches!(
        agent::quick(&document, "make the font bigger"),
        Ok(None)
    ));
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn a_check_compares_dates_in_code() {
    let mut o = office(vec![
        edit(
            json!([{"action":"set_cells","targets":["Rent!A10"],"values":[
            ["The lease starts on 1 January 2027 and ends on 31 December 2027."]]}]),
        ),
        json!({"target":"- \"starts on 1 January 2027 and ends on 31 December 2027\" is a zero-duration contract.\n- The tenant's name is missing."}),
        json!({"target":"- The contract has zero duration."}),
        edit(
            json!([{"action":"set_cells","targets":["Rent!A11"],"values":[
            ["Parking is valid from 5 May 2027 to 1 May 2027."]]}]),
        ),
        json!({"target":"- The end date is before the start date."}),
    ]);
    let (_, job) = o.add("book.xlsx");
    o.send(&job, "Add this line");
    let job = o.run(&job).unwrap();
    let last = |reply: &Value| {
        let list = reply["job"]["messages"].as_array().unwrap();
        list.last().unwrap()["text"].as_str().unwrap().to_string()
    };
    let text = last(&o.send_with(&job, "", Value::Null, "check-before-sending"));
    let (model, aside) = text.split_once("Set aside").unwrap();
    assert!(model.contains("name is missing"), "{text}");
    assert!(!model.contains("zero-duration"), "{text}");
    assert!(aside.contains("zero-duration"), "{text}");
    let text = last(&o.send_with(&job, "", Value::Null, "check-before-sending"));
    assert!(
        text.contains("Nothing else was reported.\n\nSet aside"),
        "{text}"
    );

    o.send(&job, "Add this line too");
    let job = o.run(&job).unwrap();
    let text = last(&o.send_with(&job, "", Value::Null, "check-before-sending"));
    assert!(
        text.contains("the end date 1 May 2027 is before the start date 5 May 2027"),
        "{text}"
    );
    assert!(!text.contains("Set aside"), "{text}");
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn an_older_built_in_skill_is_renewed() {
    let o = office(vec![]);
    let id = "check-before-sending";
    let new = o.engine.library_item("skill", id).unwrap();
    let mut old = new.clone();
    old["version"] = json!(1);
    old["prompt"] = json!("old");
    o.engine.store.renew("skill", id, old).unwrap();
    let bin = std::env::var_os("CL_TEST_CRAFT").unwrap();
    let again = Engine::open(&o.folder.join("data"), Path::new(&bin)).unwrap();
    assert_eq!(again.library_item("skill", id).unwrap(), new);
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn a_whole_translation_settles_names_first_and_tries_a_wrong_part_again() {
    let company = "سامبل بروبرتيز ذ.م.م";
    let target = |text: String| json!({"target":text});
    let mut o = office(vec![
        // The letter is short enough to be searched for names in one go.
        json!({"names":[
            {"name":"Sample Properties LLC","spelling":company},
            {"name":"Example Tenant","spelling":"إكزامبل تينانت"},
            {"name":"Tenant","spelling":"تينانت"},
            {"name":"Not in the text","spelling":"غير موجود"}]}),
        target("إشعار الإيجار".into()),
        // The code stands where the company belongs. The second try is right.
        target("ترسل DXB-2026-014 هذا إلى المستأجر النموذجي.".into()),
        target(format!("ترسل {company} هذا إلى المستأجر النموذجي.")),
        // Both tries lose something. The first loses less.
        target("المرجع DXB-2026-014 والإيجار مستحق.".into()),
        target("المرجع والإيجار مستحق.".into()),
        // This one never leaves English.
        target("Thank you.".into()),
        target("Thank you.".into()),
    ]);
    let template = o
        .engine
        .call(
            "template_create",
            json!({"title":"Notice","body":"# Rent notice\nSample Properties LLC sends this to Example Tenant.\nReference DXB-2026-014, rent AED 5,000 is due.\nThank you."}),
            None,
        )
        .unwrap();
    let job = o
        .engine
        .call(
            "job_create",
            json!({"title":"Notice","template":template["id"],"values":{}}),
            None,
        )
        .unwrap();
    let plan = o.send(&job, "Translate this to Arabic");
    assert!(plan["plan"].is_string(), "{plan}");
    let done = o.run(&job).unwrap();
    let body = done["body"].as_str().unwrap();
    assert!(body.contains(&format!("ترسل {company} هذا")), "{body}");
    assert!(body.contains("المرجع DXB-2026-014"), "{body}");
    assert!(body.contains("Thank you."), "{body}");
    let messages = done["messages"].as_array().unwrap();
    let note = messages.last().unwrap()["text"].as_str().unwrap();
    assert!(note.contains("5,000 is missing"), "{note}");
    assert!(note.contains("Still in English: p4"), "{note}");
    assert!(!note.contains("wrong name"), "{note}");

    let seen = o.seen.lock().unwrap();
    assert_eq!(seen.len(), 8);
    let sent = |at: usize| -> Value {
        let messages: Value = serde_json::from_str(&seen[at]).unwrap();
        serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap()
    };
    assert_eq!(sent(2)["neighbours"], json!(["Rent notice"]));
    assert_eq!(
        sent(2)["names"],
        json!([{"name":"Sample Properties LLC","spelling":company},
            {"name":"Example Tenant","spelling":"إكزامبل تينانت"}])
    );
    assert!(sent(2)["problems"].is_null());
    assert!(
        sent(3)["problems"]
            .to_string()
            .contains("Sample Properties LLC")
    );
    assert_eq!(sent(4)["names"], json!([]));
}

#[test]
#[ignore = "requires CL_TEST_CRAFT"]
fn an_open_tracked_change_says_how_to_accept_it() {
    let mut o = office(vec![json!({"target":"مبلغ التأمين 5,000 درهم."})]);
    let (_, job) = o.add("imported.docx");
    let last = |reply: &Value| {
        let list = reply["job"]["messages"].as_array().unwrap();
        list.last().unwrap()["text"].as_str().unwrap().to_string()
    };
    let marks = mark(&o.items(&job), "The deposit is AED 5,000.");
    o.send_with(&job, "", marks, "translate");
    let done = o.run(&job).unwrap();
    let items = o.items(&done);
    // The editor counts the struck-out words too, so all of it is longer.
    let mut marks = mark(&items, "مبلغ التأمين 5,000 درهم.");
    marks["anchor"]["off"] = json!(9999);
    let refused = last(&o.send_with(&done, "", marks.clone(), "translate"));
    assert!(
        refused.contains("tracked change that is still open"),
        "{refused}"
    );
    assert!(
        refused.contains("Review tab") && !refused.contains("picture"),
        "{refused}"
    );
    assert_eq!(o.items(&done), items);

    // Following that advice works: select the paragraph and press Accept once.
    let stored = o.engine.store.job(done["id"].as_str().unwrap()).unwrap();
    let mut session = o.engine.open_headless(&stored).unwrap();
    session.exec("select.range", marks).unwrap();
    session.exec("review.accept", json!({"next":true})).unwrap();
    let after = actions::outline(&mut session, "docx").unwrap();
    let item = after.iter().find(|i| i.text.starts_with("مبلغ")).unwrap();
    assert!(item.plain(), "{item:?}");
}

#[test]
fn only_plain_formatting_skips_the_model() {
    let items = vec![];
    let document = Document {
        ext: "docx",
        items: &items,
        sheets: &[],
        selected: None,
    };
    for text in [
        "don't make the headings bold",
        "make the headings bold and change the rent",
        "make it bold",
        "bold",
        "make the headings shorter",
        "what is bold",
    ] {
        assert!(agent::quick(&document, text).unwrap().is_none(), "{text}");
    }
}
