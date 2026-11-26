use std::collections::BTreeMap;

use tpd_project::Project;

use crate::codegen::{CodegenSpec, GeneratedFile, Generator};
use crate::error::EditError;

use super::{Localisation, loc_key};

impl Generator for Localisation {
    fn name(&self) -> &'static str {
        "loc"
    }

    fn generate(
        &self,
        spec: &CodegenSpec,
        _project: &Project,
    ) -> Result<Vec<GeneratedFile>, EditError> {
        let mut entries: BTreeMap<String, String> = BTreeMap::new();
        for rule in &spec.game_rules {
            let rule_key = rule
                .name_key
                .clone()
                .unwrap_or_else(|| loc_key(&[&rule.name, "NAME"]));
            entries.insert(
                rule_key,
                rule.localisation
                    .get("english")
                    .cloned()
                    .or_else(|| rule.localisation.values().next().cloned())
                    .unwrap_or_else(|| humanize(&rule.name)),
            );
            for option in &rule.options {
                let option_key = option
                    .text_key
                    .clone()
                    .unwrap_or_else(|| loc_key(&[&rule.name, &option.name]));
                entries.insert(
                    option_key,
                    option
                        .localisation
                        .get("english")
                        .cloned()
                        .or_else(|| option.localisation.values().next().cloned())
                        .unwrap_or_else(|| humanize(&option.name)),
                );
                if let Some(desc) = &option.desc_key {
                    entries.insert(desc.clone(), humanize(&option.name));
                }
            }
        }
        for entry in &spec.localisation {
            entries.insert(entry.key.clone(), entry.text.clone());
        }
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = String::from("l_english:\n");
        for (key, text) in entries {
            out.push_str(&format!(" {key}:0 \"{}\"\n", escape_loc(&text)));
        }
        Ok(vec![GeneratedFile::new(
            "loc",
            "localisation/english/typepdx_l_generated_l_english.yml",
            out,
        )])
    }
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
