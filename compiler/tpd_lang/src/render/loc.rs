use std::collections::BTreeMap;
use std::fmt::Write as _;

use tpd_span::Name;

use crate::compile::{Collected, GeneratedFile};

use super::loc_key;

pub(super) fn render_loc_files(collected: &Collected, module: &str) -> Vec<GeneratedFile> {
    let mut by_language: BTreeMap<Name, BTreeMap<String, String>> = BTreeMap::new();
    for loc in &collected.locs {
        let entries = by_language.entry(loc.language.clone()).or_default();
        for (key, text) in &loc.entries {
            entries.insert(key.as_str().to_owned(), text.clone());
        }
    }
    if !collected.game_rules.is_empty() {
        let english = by_language.entry(Name::new("english")).or_default();
        for rule in &collected.game_rules {
            english
                .entry(loc_key(&[rule.name.as_str(), "NAME"]))
                .or_insert_with(|| humanize(rule.name.as_str()));
            for option in &rule.options {
                english
                    .entry(loc_key(&[rule.name.as_str(), option.name.as_str()]))
                    .or_insert_with(|| humanize(option.name.as_str()));
            }
        }
    }
    let mut files = Vec::new();
    for (language, entries) in by_language {
        if entries.is_empty() {
            continue;
        }
        let mut out = format!("l_{language}:\n");
        for (key, text) in entries {
            let _ = writeln!(out, " {key}:0 \"{}\"", escape_loc(&text));
        }
        files.push(GeneratedFile::new(
            "loc",
            format!(
                "localisation/{language}/{module}_tpd_l_{language}.yml",
                language = language.as_str()
            ),
            out,
        ));
    }
    files
}

fn humanize(identifier: &str) -> String {
    identifier
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            match characters.next() {
                Some(first) => {
                    let mut word = first.to_uppercase().collect::<String>();
                    word.push_str(&characters.as_str().to_lowercase());
                    word
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn escape_loc(text: &str) -> String {
    text.replace('"', "'").replace('\n', " ")
}
