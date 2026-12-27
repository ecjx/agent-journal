mod common;
#[allow(dead_code)]
#[path = "../src/store/schema.rs"]
mod schema;

use std::time::{Duration, Instant};

use agent_journal::entry::Entry;
use agent_journal::sqlite;
use chrono::{Duration as Days, NaiveDate};
use rayon::prelude::*;
use rusqlite::params;

const FILES: usize = 10_000;
const ENTRIES_PER_FILE: usize = 3;
const VOCABULARY: usize = 5_000;
const WORDS_PER_BODY: usize = 150;
const DAYS_SPANNED: usize = 1_000;
const WARM_RUNS: usize = 5;

/// A deterministic stream of numbers, so every run builds the same journal.
struct Sequence(u64);

impl Sequence {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

fn vocabulary() -> Vec<String> {
    let mut sequence = Sequence(7);
    (0..VOCABULARY)
        .map(|_| {
            let length = 4 + (sequence.next() % 7) as usize;
            (0..length)
                .map(|_| char::from(b'a' + (sequence.next() % 26) as u8))
                .collect()
        })
        .collect()
}

fn entry(file: usize, index: usize, words: &[String]) -> Entry {
    let mut sequence = Sequence((file * ENTRIES_PER_FILE + index) as u64 + 1);
    let body: Vec<&str> = (0..WORDS_PER_BODY)
        .map(|_| words[(sequence.next() as usize) % words.len()].as_str())
        .collect();
    let day =
        NaiveDate::from_ymd_opt(2024, 1, 1).unwrap() + Days::days((file % DAYS_SPANNED) as i64);
    Entry {
        id: format!(
            "{:032x}",
            (file * ENTRIES_PER_FILE + index) as u128 * 0x9e37_79b9_7f4a_7c15
        ),
        created_at: format!("{}T10:{:02}:{:02}.000Z", day, index, file % 60),
        day: day.to_string(),
        agent: "claude".into(),
        model: None,
        session: format!("session-{file:05}"),
        branch: Some("main".into()),
        head: None,
        kind: "note".into(),
        title: format!("{} {} {}", body[0], body[1], body[2]),
        body: body.join(" "),
        topics: vec![words[file % 200].clone()],
        commits: Vec::new(),
    }
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

#[test]
#[ignore = "builds 10,000 part files; run with: cargo test --release --test perf -- --ignored --nocapture"]
fn ten_thousand_parts_stay_fast() {
    let scratch = common::Scratch::new();
    let folder = scratch.repo.join(".journal/db").join(common::MACHINE);
    let words = vocabulary();
    let started = Instant::now();
    (0..FILES).into_par_iter().for_each(|file| {
        let path = folder.join(format!("session-{file:05}-{:08x}.db", file));
        let mut connection = sqlite::open_to_write(&path).unwrap();
        connection
            .pragma_update(None, "page_size", schema::PAGE_SIZE)
            .unwrap();
        sqlite::create_schema(&mut connection, schema::SCHEMA, schema::SCHEMA_VERSION).unwrap();
        connection
            .pragma_update(None, "synchronous", "OFF")
            .unwrap();
        let transaction = connection.transaction().unwrap();
        transaction
            .execute_batch(schema::REPLACEMENT_GUARDS)
            .unwrap();
        for index in 0..ENTRIES_PER_FILE {
            let row = entry(file, index, &words);
            transaction
                .execute(
                    "INSERT INTO entries VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        row.id,
                        row.created_at,
                        row.day,
                        row.agent,
                        row.model,
                        row.session,
                        row.branch,
                        row.head,
                        row.kind,
                        row.title,
                        row.body
                    ],
                )
                .unwrap();
            transaction
                .execute(
                    "INSERT INTO entry_topics VALUES (?, ?)",
                    params![row.id, row.topics[0]],
                )
                .unwrap();
        }
        transaction.commit().unwrap();
    });
    println!(
        "built {FILES} parts, {} entries, in {:?}",
        FILES * ENTRIES_PER_FILE,
        started.elapsed()
    );

    let timed = |tool: &str, args: &[&str], stdin: &str| {
        let started = Instant::now();
        scratch.ok(tool, args, stdin);
        started.elapsed()
    };
    let first_sync = timed("search", &["qqqqqqqq"], "");
    let rare = &words[4_321];
    let common_word = &words[0][..3];
    let typo = format!("{}x", &words[1_234]);
    let inside = &words.iter().find(|word| word.len() >= 8).unwrap()[2..6];
    assert!(
        !scratch
            .ok("search", &[inside], "")
            .starts_with("no entries match"),
        "{inside} should be found inside a word"
    );
    let day = "2025-06-01";
    let warm =
        |tool: &str, args: &[&str]| median((0..WARM_RUNS).map(|_| timed(tool, args, "")).collect());
    let search_rare = warm("search", &[rare]);
    let search_common = warm("search", &[common_word]);
    let search_typo = warm("search", &[&typo]);
    let search_inside = warm("search", &[inside]);
    let search_topic = warm("search", &["--topic", &words[7]]);
    let read_day = warm("read", &[day]);
    let add = median(
        (0..WARM_RUNS)
            .map(|run| {
                timed(
                    "journal",
                    &["add"],
                    &format!(
                        "agent: claude\nsession: timing\nkind: note\ntitle: Run {run}\n\nTimed.\n"
                    ),
                )
            })
            .collect(),
    );
    let after_add = timed("search", &["Timed"], "");
    let cache_size = std::fs::metadata(scratch.repo.join(".journal/cache/index.db"))
        .unwrap()
        .len();
    println!("first sync (search, cold cache): {first_sync:?}");
    println!("warm search, rare word:           {search_rare:?}");
    println!("warm search, common trigram:      {search_common:?}");
    println!("warm search, typo widened:        {search_typo:?}");
    println!("warm search, inside a word:       {search_inside:?}");
    println!("warm search, --topic:             {search_topic:?}");
    println!("warm read of a day:               {read_day:?}");
    println!("journal add:                      {add:?}");
    println!("search after an add (one file):   {after_add:?}");
    println!(
        "cache size:                       {} MB",
        cache_size / 1_000_000
    );
    if cfg!(debug_assertions) {
        println!("debug build: targets not checked");
        return;
    }
    assert!(
        first_sync < Duration::from_secs(3),
        "first sync {first_sync:?}"
    );
    for (what, time) in [
        ("rare", search_rare),
        ("common", search_common),
        ("typo", search_typo),
        ("inside", search_inside),
        ("topic", search_topic),
    ] {
        assert!(
            time < Duration::from_millis(50),
            "warm search {what} {time:?}"
        );
    }
    assert!(
        read_day < Duration::from_millis(20),
        "warm read {read_day:?}"
    );
    assert!(add < Duration::from_millis(50), "add {add:?}");
}
