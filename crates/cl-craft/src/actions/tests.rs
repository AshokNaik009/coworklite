use super::*;
use crate::Headless;
use std::path::Path;

/// A deck of three slides that only knows where it is.
struct Deck {
    slides: Vec<u64>,
    showing: usize,
}

impl Surface for Deck {
    fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        if method == "document.inspect" {
            let slides: Vec<Value> = self.slides.iter().map(|id| json!({"id":id})).collect();
            return Ok(json!({"slides":slides,"selection":{"slide":self.showing}}));
        }
        let place = |key: &str| params["params"][key].as_u64().unwrap() as usize;
        match params["command"].as_str().unwrap() {
            "slide.go" => self.showing = place("index"),
            "slide.delete" => {
                self.slides.remove(place("index"));
                self.showing = self.showing.min(self.slides.len() - 1);
            }
            "slide.new" => {
                self.showing = place("at");
                self.slides.insert(self.showing, 99);
            }
            _ => {}
        }
        Ok(json!({}))
    }
}

fn titles(count: usize) -> Vec<Item> {
    (0..count)
        .map(|slide| Item {
            id: format!("s{}.1", slide + 1),
            kind: "title".into(),
            text: format!("Title {}", slide + 1),
            style: String::new(),
            result: Shown::default(),
            place: Place::Shape {
                slide,
                id: 2,
                cell: None,
            },
        })
        .collect()
}

fn shown_after(start: usize, plan: Value) -> (Vec<u64>, usize) {
    let mut deck = Deck {
        slides: vec![10, 11, 12],
        showing: start,
    };
    let plan: Vec<Action> = serde_json::from_value(plan).unwrap();
    apply(&mut deck, "pptx", &titles(3), &[], &plan, false, &|| false).unwrap();
    (deck.slides, deck.showing)
}

#[test]
fn the_slide_that_was_showing_comes_back() {
    let bold = json!([{"action":"format_text","targets":["s1.1","s2.1","s3.1"],"bold":true}]);
    assert_eq!(shown_after(0, bold.clone()).1, 0);
    assert_eq!(shown_after(1, bold).1, 1);
    // The slide is followed, not its number.
    let gone = |n: &str| json!([{"action":"delete_part","targets":[n]}]);
    assert_eq!(shown_after(2, gone("s1")), (vec![11, 12], 1));
    // Its own slide is gone: the one now in its place, or the last.
    assert_eq!(shown_after(1, gone("s2")), (vec![10, 12], 1));
    assert_eq!(shown_after(2, gone("s3")), (vec![10, 11], 1));
    // A new slide is what the person wants to see.
    let new = json!([{"action":"insert_after","targets":["s1.1"],"title":"New","text":"Body"}]);
    assert_eq!(shown_after(2, new), (vec![10, 99, 11, 12], 1));
}

#[test]
#[ignore = "requires the pinned Craft CLIs in CL_TEST_CRAFT"]
fn deckcraft_stays_on_the_slide_and_saves_the_edit() {
    let bin = std::env::var_os("CL_TEST_CRAFT").expect("Set CL_TEST_CRAFT");
    let folder = std::env::temp_dir().join(format!("cl-craft-slide-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let root = folder.canonicalize().unwrap();
    let mut deck = Headless::start("deckcraft", Path::new(&bin), &root).unwrap();
    deck.exec("file.new", json!({})).unwrap();
    for title in ["One", "Two", "Three"] {
        deck.exec(
            "slide.new",
            json!({"layout":"titleAndContent","title":title,"body":"Text"}),
        )
        .unwrap();
    }
    deck.exec("slide.go", json!({"index":1})).unwrap();
    let items = outline(&mut deck, "pptx").unwrap();
    let targets: Vec<&str> = items
        .iter()
        .filter(|i| ["One", "Two", "Three"].contains(&i.text.as_str()))
        .map(|i| i.id.as_str())
        .collect();
    assert_eq!(targets.len(), 3);
    let plan: Vec<Action> =
        serde_json::from_value(json!([{"action":"format_text","targets":targets,"bold":true}]))
            .unwrap();
    apply(&mut deck, "pptx", &items, &[], &plan, false, &|| false).unwrap();
    assert_eq!(slides_now(&mut deck).unwrap().1, 1);
    let actual = outline(&mut deck, "pptx").unwrap();
    verify("pptx", &items, &items, &actual, false).unwrap();
    let out = root.join("out.pptx");
    deck.save(&out).unwrap();
    drop(deck);
    let mut again = Headless::open("deckcraft", Path::new(&bin), &root, &out).unwrap();
    verify(
        "pptx",
        &items,
        &items,
        &outline(&mut again, "pptx").unwrap(),
        false,
    )
    .unwrap();
    drop(again);
    std::fs::remove_dir_all(&folder).unwrap();
}
