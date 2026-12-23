use std::collections::BTreeMap;

use serde_json::json;

use crate::{
    LIBRARY, complete,
    names::{CustomNames, Names},
    reference::{self, Format},
    server::Server,
};

fn names(custom: serde_json::Value, modernized: bool) -> Names {
    let custom: BTreeMap<String, CustomNames> = serde_json::from_value(custom).unwrap();
    let (names, unknown) = Names::new(&LIBRARY, &custom, false, modernized);
    assert!(unknown.is_empty(), "{unknown:?}");
    names
}

/// Each reference found: its text, its work's id, and how it's written
fn found_with(names: &Names, text: &str) -> Vec<(String, String, String)> {
    (reference::search(&LIBRARY, names, text).into_iter())
        .map(|r| {
            let written = Format::default().reference(names.display(r.work), &r.segments);
            (
                text[r.bytes].to_string(),
                LIBRARY.works[r.work].id.clone(),
                written,
            )
        })
        .collect()
}

fn written(text: &str) -> Vec<String> {
    let names = names(json!({}), false);
    found_with(&names, text)
        .into_iter()
        .map(|(_, _, w)| w)
        .collect()
}

fn labels(text: &str) -> Vec<String> {
    let names = names(json!({}), false);
    let found = complete::complete(&LIBRARY, &names, &Format::default(), text, text.len());
    found.into_iter().map(|c| c.label).collect()
}

#[test]
fn ignores_case_and_spaces() {
    for text in [
        "WLC108",
        "WLC 108",
        "wlc108",
        "wlc  108",
        "Westminster Larger Catechism 108",
        "the larger catechism, Q. 108",
        "WLC Q&A 108",
        "WLCQ108",
    ] {
        assert_eq!(written(text), ["WLC 108"], "{text}");
    }
    for text in [
        "2LCF 1.1",
        "2lcf1.1",
        "2 LCF 1:1",
        "LBCF 1689 1.1",
        "lbcf1689 1:1",
        "1689 Confession 1.1",
        "2LCF chapter 1, paragraph 1",
        "2LCF ch. 1 par. 1",
        "2LCF I.1",
    ] {
        assert_eq!(written(text), ["2LCF 1.1"], "{text}");
    }
    assert_eq!(written("WCF 1646 1.1"), ["WCF 1.1"]);
    assert_eq!(written("WCF 1788 23.3"), ["WCF 1788 23.3"]);
    assert_eq!(
        written("Apostles' Creed 3, apostles’ creed 4"),
        ["Apostles’ Creed 3", "Apostles’ Creed 4"]
    );
    assert_eq!(written("WCF XXI.5; WCF IV"), ["WCF 21.5", "WCF 4"]);
}

#[test]
fn ranges_and_lists() {
    assert_eq!(
        written("see WCF 1.1-3,5; 2.1–3.2 there"),
        ["WCF 1.1-3,5; 2.1-3.2"]
    );
    assert_eq!(written("WLC 1-3, 5; 9"), ["WLC 1-3,5,9"]);
    assert_eq!(written("WCF 1, 3-4"), ["WCF 1,3-4"]);
    assert_eq!(written("WCF 1; 3.2"), ["WCF 1; 3.2"]);
    assert_eq!(written("HC LD 7"), ["HC 20-23"]);
    assert_eq!(written("Heidelberg Lord’s Day 1"), ["HC 1-2"]);
    assert_eq!(
        written("CD 3/4.5, CD 4.5, CD III/IV.5"),
        ["CD 3.5", "CD 3.5", "CD 3.5"]
    );
}

#[test]
fn stops_at_other_things() {
    assert_eq!(written("WCF 1.1, 2 Tim 3:16"), ["WCF 1.1"]);
    assert_eq!(
        written("WCF 1.1; 2LCF 1.1, 39 Articles 6"),
        ["WCF 1.1", "2LCF 1.1", "39 Articles 6"]
    );
    assert_eq!(written("WLC 108, 500 people"), ["WLC 108"]);
    assert_eq!(written("WLC 108 - 3 things"), ["WLC 108"]);
    assert_eq!(written("WCF 1. Then"), ["WCF 1"]);
    assert_eq!(written("the WCF I think"), ["WCF"]);
    assert_eq!(written("The WLC (1647) says"), ["WLC"]);
    assert_eq!(
        written("the apostles in 500 BC, and hc svnt; a savoy cabbage"),
        [""; 0]
    );
    assert_eq!(written("the Nicene Creed"), ["Nicene Creed"]);
    assert_eq!(written("WLCs xWLC 1"), [""; 0]);
}

#[test]
fn custom_ids() {
    let custom = names(
        json!({ "lbcf1689": "LBC", "lbcf1677": false, "wcf1646": ["Westminster", "W"], "belgic1561": "1561", "bc1695": "BC" }),
        false,
    );
    let ids = |text| {
        found_with(&custom, text)
            .into_iter()
            .map(|(_, id, w)| (id, w))
            .collect::<Vec<_>>()
    };
    let pair = |id: &str, w: &str| vec![(id.to_string(), w.to_string())];
    // The new name is how it's written, and the others still work
    for text in ["lbc 1.1", "LBC1.1", "2LCF 1.1", "lbcf1689 1.1"] {
        assert_eq!(ids(text), pair("lbcf1689", "LBC 1.1"), "{text}");
    }
    assert_eq!(ids("w 1.1"), pair("wcf1646", "Westminster 1.1"));
    assert_eq!(ids("lbcf1677 1.1"), []);
    // A name can be all digits, and can be taken from another work
    assert_eq!(ids("1561 3"), pair("belgic1561", "1561 3"));
    assert_eq!(ids("BC 3"), pair("bc1695", "BC 3"));
}

#[test]
fn every_work_is_written_as_itself() {
    for modernized in [false, true] {
        let names = names(json!({}), modernized);
        for (i, work) in LIBRARY.works.iter().enumerate() {
            let place = if work.is_whole() {
                ""
            } else if work.has_chapters() {
                " 1.1"
            } else {
                " 1"
            };
            let text = format!("{}{place}", names.display(i));
            assert_eq!(
                found_with(&names, &text),
                [(text.clone(), work.id.clone(), text.clone())]
            );
        }
    }
    let names = names(json!({}), true);
    assert_eq!(found_with(&names, "WCF 1.1")[0].1, "wcf1646-modernized");
}

#[test]
fn completes_works() {
    assert_eq!(labels("see WL")[0], "WLC");
    assert_eq!(labels("2l")[0], "2LCF");
    assert_eq!(labels("the shorter")[0], "WSC");
    assert_eq!(labels("lbcf16")[0], "2LCF");
    assert!(labels("Westminster ").len() >= 3);
    assert_eq!(labels("nicene cr")[0], "Nicene Creed");
    assert_eq!(labels("bc")[0], "BC");
    assert!(
        labels("the").is_empty()
            && labels("this or ").is_empty()
            && labels("a").is_empty()
            && labels("WLC 108 and then").is_empty()
    );
}

/// With `only-ids`, only the works in `ids` are suggested, but the others are still read
#[test]
fn completes_only_ids() {
    let ids = json!({ "lbcf1689": "2LCF", "wsc": true, "wcf1646": "West", "wlc": false, "wlc-modernized": false });
    let only = server(json!({ "ids": ids, "only-ids": true }), "HC 1, WLC 1");
    let labels = |text| only.complete_text(text);
    assert_eq!(labels("2l"), ["2LCF"]);
    assert_eq!(labels("west")[..2], ["West 1", "West 2"]);
    assert_eq!(labels("2LCF 2."), ["2LCF 2.1", "2LCF 2.2", "2LCF 2.3"]);
    assert_eq!(
        labels("WSC 10"),
        [
            "WSC 10", "WSC 100", "WSC 101", "WSC 102", "WSC 103", "WSC 104", "WSC 105", "WSC 106",
            "WSC 107"
        ]
    );
    for text in ["heid", "HC 1", "WLC", "WLC 1", "WCF 1788 1", "WSC (mod"] {
        assert!(labels(text).is_empty(), "{text}: {:?}", labels(text));
    }
    // After a work that isn't suggested, one that is
    assert_eq!(labels("HC 1, 2LCF 2.")[0], "2LCF 2.1");
    // The Heidelberg is still read; the WLC is left out
    let messages: Vec<String> = (only
        .diagnostics(&"file:///a.md".parse().unwrap())
        .into_iter())
    .map(|d| d.message)
    .collect();
    assert_eq!(messages.len(), 1);
    assert!(messages[0].starts_with("HC 1: "), "{messages:?}");
    // Without it, `ids` only names works
    let all = server(json!({ "ids": { "lbcf1689": "2LCF" } }), "");
    assert_eq!(all.complete_text("heid")[0], "HC");
    // Nothing in `ids`, nothing suggested
    assert!(
        server(json!({ "only-ids": true }), "")
            .complete_text("2l")
            .is_empty()
    );
}

#[test]
fn completes_places() {
    // A work's chapters or questions, all of them
    assert_eq!(
        labels("2lcf ")[..32],
        (1..=32).map(|n| format!("2LCF {n}")).collect::<Vec<_>>()
    );
    assert_eq!(labels("WLC")[..196], labels("WLC ")[..196]);
    assert_eq!(labels("WLC")[195..], ["WLC 196", "wlc-modernized"]);
    assert_eq!(
        labels("BC ")[36..],
        [
            "BC 37",
            "Baptist Catechism",
            "Baptist Catechism (modernized)"
        ]
    );
    assert_eq!(
        labels("WLC10"),
        [
            "WLC 10", "WLC 100", "WLC 101", "WLC 102", "WLC 103", "WLC 104", "WLC 105", "WLC 106",
            "WLC 107", "WLC 108", "WLC 109"
        ]
    );
    assert_eq!(labels("WLC Q. 19").len(), 8);
    // A chapter's paragraphs
    assert_eq!(
        labels("2lcf 1"),
        [
            "2LCF 1", "2LCF 10", "2LCF 11", "2LCF 12", "2LCF 13", "2LCF 14", "2LCF 15", "2LCF 16",
            "2LCF 17", "2LCF 18", "2LCF 19"
        ]
    );
    assert_eq!(labels("2lcf 2:"), ["2LCF 2.1", "2LCF 2.2", "2LCF 2.3"]);
    assert_eq!(labels("2lcf 1.1"), ["2LCF 1.1", "2LCF 1.10"]);
    // Ranges, then ones that end in a later chapter
    assert_eq!(
        labels("2LCF 2.1-")[..3],
        ["2LCF 2.1-2", "2LCF 2.1-3", "2LCF 2.1-3.1"]
    );
    assert_eq!(labels("2LCF 2.1-3.")[0], "2LCF 2.1-3.1");
    assert_eq!(labels("WLC 194-"), ["WLC 194-195", "WLC 194-196"]);
    assert_eq!(labels("WCF 31-"), ["WCF 31-32", "WCF 31-33"]);
    // Lists
    assert_eq!(labels("2LCF 2.1,"), ["2LCF 2.1,2", "2LCF 2.1,3"]);
    assert_eq!(labels("2LCF 2.1; ")[0], "2LCF 2.1; 3");
    assert_eq!(labels("2LCF 2.1; 3.")[0], "2LCF 2.1; 3.1");
    assert_eq!(labels("WLC 1-3, 5")[0], "WLC 1-3,5");
    assert!(labels("WLC 999").is_empty() && labels("WCF 1.1 and ").is_empty());
}

#[test]
fn everything_written_reads_back() {
    let names = names(json!({}), false);
    for text in [
        "WCF 1.1-3,5; 2.1-3.2,4",
        "WCF 1,3-4; 5.1",
        "WCF 1.1; 2",
        "WCF 1-2.3,4",
        "WLC 1-3,5",
        "CD 3.5; 5.1",
    ] {
        assert_eq!(found_with(&names, text)[0].2, text);
    }
}

fn server(settings: serde_json::Value, text: &str) -> Server {
    let mut server = Server::new(&LIBRARY, vec![]);
    server.configure(settings).unwrap();
    server.open("file:///a.md".parse().unwrap(), text.into());
    server
}

fn at(line: u32, character: u32) -> serde_json::Value {
    json!({
        "textDocument": { "uri": "file:///a.md" },
        "position": { "line": line, "character": character },
        "context": { "includeDeclaration": true },
    })
}

fn request<P: serde::de::DeserializeOwned>(value: serde_json::Value) -> P {
    serde_json::from_value(value).unwrap()
}

#[test]
fn diagnostics() {
    let server = server(
        json!({}),
        "é WLC 197, WCF 34.1, WCF 1.11, WCF 1.5-2, WLC 1, WLC",
    );
    let found = server.diagnostics(&"file:///a.md".parse().unwrap());
    let messages: Vec<&str> = found.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "WLC 197 does not exist: WLC has 196 questions",
            "WCF 34.1 does not exist: WCF has 33 chapters",
            "WCF 1.11 does not exist: WCF 1 has 10 paragraphs",
            "WCF 1.5-2 does not exist: This range ends before it starts",
            "WLC 1: What is the chief and highest end of man?",
        ]
    );
    assert_eq!(found[0].range.start.character, 2);
}

#[test]
fn hover_and_definition() {
    let server = server(
        json!({ "ids": { "lbcf1689": "LBC" } }),
        "See wsc1 and the 1689 Confession",
    );
    let hover = json!(server.hover(request(at(0, 5))));
    let text = hover["contents"]["value"].as_str().unwrap();
    assert!(
        text.contains("**What is the chief end of man?**") && text.contains("1 Corinthians 10:31"),
        "{text}"
    );
    assert!(
        text.contains("WLC 1")
            && text.contains("https://symbolics.dev/wsc/1")
            && !text.contains("wsc-modernized"),
        "{text}"
    );
    let location = server.definition(request(at(0, 5))).unwrap();
    assert_eq!(location.uri.as_str(), "creed://wsc");
    let document = server.whole_document("creed://wsc").unwrap();
    let line = document["text"]
        .as_str()
        .unwrap()
        .lines()
        .nth(location.range.start.line as usize);
    assert_eq!(line, Some("**1. What is the chief end of man?**"));
    assert_eq!(
        server.definition(request(at(0, 20))).unwrap().uri.as_str(),
        "creed://lbcf1689"
    );
    assert!(server.hover(request(at(0, 1))).is_none());
}

/// Every place's line in its document leads back to it
#[test]
fn documents() {
    for work in &LIBRARY.works {
        let document = crate::document::Document::new(work, true, 80);
        for unit in &work.units {
            let loc = crate::data::Loc {
                chapter: unit.chapter,
                number: Some(unit.number),
            };
            let line = document.line_of(Some(loc));
            assert_eq!(document.at(line), Some(loc));
            let text = document.text.lines().nth(line as usize).unwrap();
            assert!(
                text.starts_with(&format!("**{}", unit.id())),
                "{} {text}",
                work.id
            );
        }
    }
}

#[test]
fn references_overlap() {
    let server = server(
        json!({}),
        "WCF 1.2\nWCF 1.1-3\nWCF 1\nWCF 2\n2LCF 1.2\nWCF 1.3",
    );
    let found = server.references(request(at(0, 1))).unwrap().run();
    let lines: Vec<u32> = found.iter().map(|l| l.range.start.line).collect();
    assert_eq!(lines, [0, 1, 2]);
}

#[test]
fn code_actions() {
    let server = server(json!({}), "wsc1 here");
    let mut params = at(0, 1);
    params["range"] =
        json!({ "start": { "line": 0, "character": 1 }, "end": { "line": 0, "character": 1 } });
    params["context"] = json!({ "diagnostics": [] });
    let actions = json!(server.code_actions(request(params)));
    assert_eq!(actions[0]["title"], "Reformat as \"WSC 1\"");
    assert_eq!(actions[1]["title"], "Insert quote");
    let edit = &actions[1]["edit"]["changes"]["file:///a.md"][0]["newText"];
    assert_eq!(
        edit,
        "\n> What is the chief end of man?\n>\n> Man’s chief end is to glorify God, and to enjoy him for ever.\n> — WSC 1"
    );
}

#[test]
fn searches_and_locates() {
    let server = server(json!({}), "");
    let found = server.search("wsc \"effectual calling\"");
    assert!(
        found.iter().any(|f| f.reference == "WSC 31")
            && found.iter().all(|f| f.uri.as_str() == "creed://wsc")
    );
    assert!(server.search("effectual calling").len() > found.len());
    assert!(server.locate("wlc108").is_some() && server.locate("apostles").is_some());
    assert!(server.locate("wlc 999").is_none() && server.locate("nothing").is_none());
}

#[test]
fn bad_settings_say_why() {
    let mut server = Server::new(&LIBRARY, vec![]);
    assert!(
        server
            .configure(json!({ "ids": { "lbcf": "2LCF" } }))
            .unwrap_err()
            .contains("lbcf1689")
    );
    assert!(
        server
            .configure(json!({ "idz": {} }))
            .unwrap_err()
            .contains("idz")
    );
    assert!(server.configure(json!({ "ids": [] })).is_ok());
}

/// Notes in the workspace are searched, but not binary files or those of other kinds
#[test]
fn searches_files() {
    let dir = std::env::temp_dir().join(format!("creed-lsp-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("a folder")).unwrap();
    std::fs::write(dir.join("b.md"), "WLC108").unwrap();
    std::fs::write(dir.join("a folder/é.txt"), "\nQ, wlc 107-109").unwrap();
    std::fs::write(dir.join("c.md"), "\0 WLC 108").unwrap();
    std::fs::write(dir.join("d.html"), "WLC 108").unwrap();
    let mut server = Server::new(&LIBRARY, vec![dir.clone()]);
    server.open("file:///a.md".parse().unwrap(), "WLC 108".into());
    let found = server.references(request(at(0, 1))).unwrap().run();
    let paths: Vec<_> = found
        .iter()
        .filter_map(|l| crate::workspace::uri_to_path(&l.uri))
        .collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        paths,
        ["/a.md".into(), dir.join("a folder/é.txt"), dir.join("b.md")]
    );
    assert_eq!(found[1].range.start.character, 3);
}

/// Documents' lines are at most 80 characters, but for headings and a passage that's longer, and
/// have the same words as without a limit
#[test]
fn documents_wrap() {
    let words = |text: &str| {
        text.split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>()
    };
    for work in &LIBRARY.works {
        let wrapped = crate::document::Document::new(work, true, 80).text;
        let whole = crate::document::Document::new(work, true, 0).text;
        assert_eq!(words(&wrapped), words(&whole));
        for line in wrapped.lines().filter(|line| line.chars().count() > 80) {
            assert!(
                line.starts_with('#') || !line.trim_end_matches(';').contains("; "),
                "{line}"
            );
        }
    }
}

/// A search again finds what changed since the last one
#[test]
fn searches_changed_files() {
    let dir = std::env::temp_dir().join(format!("creed-lsp-cache-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.md"), "WLC 108").unwrap();
    std::fs::write(dir.join("b.md"), "WLC 108").unwrap();
    let mut server = Server::new(&LIBRARY, vec![dir.clone()]);
    server.open("file:///a.md".parse().unwrap(), "WLC 108".into());
    let count = |server: &Server| server.references(request(at(0, 1))).unwrap().run().len();
    let first = (count(&server), count(&server));
    std::fs::write(dir.join("a.md"), "WLC 108, and WLC 107-109").unwrap();
    std::fs::remove_file(dir.join("b.md")).unwrap();
    let changed = count(&server);
    // Settings change what's a reference
    server
        .configure(json!({ "ids": { "wlc": false, "wlc-modernized": false } }))
        .unwrap();
    let none = server.references(request(at(0, 1))).is_none();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((first, changed, none), ((3, 3), 3, true));
}

/// In a work's document, proofs are left to a Bible's language server, and definition has nowhere
/// to go
#[test]
fn leaves_proofs_alone() {
    let server = server(json!({}), "");
    let text = server.whole_document("creed://wsc").unwrap();
    let lines: Vec<&str> = text["text"].as_str().unwrap().lines().collect();
    let ask = |line: usize| {
        let mut params = at(line as u32, 2);
        params["textDocument"]["uri"] = json!("creed://wsc");
        params
    };
    let question = lines.iter().position(|l| l.starts_with("**1. ")).unwrap();
    let proofs = question + 4;
    assert!(
        lines[proofs].starts_with("*1 Corinthians 10:31"),
        "{}",
        lines[proofs]
    );
    assert!(server.hover(request(ask(question))).is_some());
    assert!(server.hover(request(ask(proofs))).is_none());
    assert!(server.references(request(ask(question))).is_some());
    assert!(server.references(request(ask(proofs))).is_none());
    assert!(server.definition(request(ask(question))).is_none());
}
