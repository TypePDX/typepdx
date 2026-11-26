//! Rendering collected declarations into PDX overlay files.

mod character;
mod decision;
mod descriptor;
mod event;
mod focus;
mod game_rule;
mod gfx;
mod history;
mod idea;
mod loc;
mod registry;
mod technology;

use crate::ast::Guard;

pub(crate) use descriptor::render_descriptor;
pub(crate) use registry::render_files;

fn indent(level: usize) -> String {
    "\t".repeat(level)
}

pub(super) fn reindent(text: &str, level: usize) -> String {
    let prefix = indent(level);
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            out.push('\n');
        } else {
            out.push_str(&prefix);
            out.push_str(trimmed.trim_start());
            out.push('\n');
        }
    }
    out
}

pub(super) fn loc_key(parts: &[&str]) -> String {
    let joined = parts.join("_");
    let with_prefix = if joined.to_ascii_uppercase().starts_with("TPD_") {
        joined
    } else {
        format!("TPD_{joined}")
    };
    with_prefix
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub(super) fn guard_condition(guard: &Guard) -> String {
    match guard {
        Guard::GameRule { rule, option } => {
            format!("has_game_rule = {{ rule = {rule} option = {option} }}")
        }
        Guard::Dlc { name } => format!("has_dlc = \"{name}\""),
    }
}
