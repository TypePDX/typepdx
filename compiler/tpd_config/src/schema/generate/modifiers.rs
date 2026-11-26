//! Pass 2: modifiers, which need the category scope lists from pass 1.

use tpd_span::Name;

use crate::cwt::CwtEntry;
use crate::schema::{ModifierDef, Schema};

use super::{atom_string, block_of, normalize_atom};

pub(super) fn parse_modifiers(entry: &CwtEntry, schema: &mut Schema) {
    let Some(block) = block_of(&entry.value) else {
        return;
    };
    for field in block.fields() {
        let name = normalize_atom(&field.key);
        let category = atom_string(&field.value).unwrap_or_else(|| Name::new(""));
        let scopes = schema
            .modifier_categories
            .get(category.as_str())
            .cloned()
            .unwrap_or_default();
        schema.modifiers.insert(
            name,
            ModifierDef {
                category,
                scopes,
                loc: entry.loc.clone(),
            },
        );
    }
}
