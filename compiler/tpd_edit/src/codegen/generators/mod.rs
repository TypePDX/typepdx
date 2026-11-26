//! Individual code generators and the shared helpers they use.

mod gfx;
mod localisation;
mod on_actions;
mod rules;
mod state;

use tpd_syntax::{AstNode, Block, SourceFile, parse_pdx};

use crate::error::EditError;
use crate::ir::{PdxBlock, PdxValue};

use super::write::Generator;

/// Game-rule generator.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rules;

/// On-action generator.
#[derive(Debug, Clone, Copy)]
pub(super) struct OnActions;

/// Localisation generator.
#[derive(Debug, Clone, Copy)]
pub(super) struct Localisation;

/// Gfx generator.
#[derive(Debug, Clone, Copy)]
pub(super) struct Gfx;

/// State history delta generator.
#[derive(Debug, Clone, Copy)]
pub(super) struct StateDeltas;

/// The generators in output order.
pub fn generators() -> &'static [&'static dyn Generator] {
    &[&Rules, &OnActions, &Localisation, &Gfx, &StateDeltas]
}

fn loc_key(parts: &[&str]) -> String {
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

fn snippet_value(text: &str) -> Result<PdxValue, EditError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(PdxValue::atom("yes"));
    }
    let document = format!("tpd_snippet = {trimmed}");
    let parse = parse_pdx(document.as_bytes());
    if !parse.errors().is_empty() {
        return Err(EditError::InvalidValue {
            value: trimmed.to_owned(),
        });
    }
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return Err(EditError::InvalidValue {
            value: trimmed.to_owned(),
        });
    };
    let Some(root) = source.statements().next() else {
        return Err(EditError::InvalidValue {
            value: trimmed.to_owned(),
        });
    };
    if let Some(block) = root.block() {
        Ok(PdxValue::Block(block_to_ir(&block)))
    } else if let Some(value) = root.value() {
        Ok(PdxValue::atom(value.text().trim().to_owned()))
    } else {
        Ok(PdxValue::atom("yes"))
    }
}

fn block_to_ir(block: &Block) -> PdxBlock {
    let mut converted = PdxBlock::new();
    for statement in block.statements() {
        let key = statement
            .key_token()
            .map_or_else(String::new, |token| token.text().to_owned());
        if let Some(child) = statement.block() {
            converted.set_block(key, block_to_ir(&child));
        } else if let Some(value) = statement.value() {
            converted.set(key, PdxValue::atom(value.text().trim().to_owned()));
        }
    }
    converted
}
