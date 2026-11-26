use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::EditError;

/// Root codegen feature specification.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CodegenSpec {
    /// Game-rule declarations.
    #[serde(default)]
    pub game_rules: Vec<GameRuleSpec>,
    /// On-action dispatch declarations.
    #[serde(default)]
    pub on_actions: Vec<OnActionSpec>,
    /// Explicit localisation entries (rule/option localisation is generated too).
    #[serde(default)]
    pub localisation: Vec<LocEntry>,
    /// Gfx sprite declarations.
    #[serde(default)]
    pub gfx: Vec<GfxSprite>,
    /// State history deltas.
    #[serde(default)]
    pub state_deltas: Vec<StateDelta>,
}

impl CodegenSpec {
    /// Loads a spec from JSON.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read or parsed.
    pub fn from_path(path: &Path) -> Result<Self, EditError> {
        let text = std::fs::read_to_string(path).map_err(|source| EditError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        serde_json::from_str(&text).map_err(|source| EditError::Json {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Game-rule declaration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameRuleSpec {
    /// Rule name (script identifier).
    pub name: String,
    /// Localisation key of the rule title (defaults to `TPD_<NAME>_NAME`).
    #[serde(default)]
    pub name_key: Option<String>,
    /// Optional rule group script id.
    #[serde(default)]
    pub group: Option<String>,
    /// Optional rule group localisation key.
    #[serde(default)]
    pub group_key: Option<String>,
    /// Optional rule icon (GFX sprite name).
    #[serde(default)]
    pub icon: Option<String>,
    /// Optional required DLC.
    #[serde(default)]
    pub required_dlc: Option<String>,
    /// Default option name.
    #[serde(default)]
    pub default: Option<String>,
    /// Options.
    #[serde(default)]
    pub options: Vec<GameRuleOption>,
    /// Rule title localisation by language.
    #[serde(default)]
    pub localisation: BTreeMap<String, String>,
}

/// Game-rule option.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameRuleOption {
    /// Option name (script identifier).
    pub name: String,
    /// Localisation key of the option (defaults to `TPD_<RULE>_<OPTION>`).
    #[serde(default)]
    pub text_key: Option<String>,
    /// Optional localisation key of the option description.
    #[serde(default)]
    pub desc_key: Option<String>,
    /// Optional required DLC for this option.
    #[serde(default)]
    pub required_dlc: Option<String>,
    /// Option text localisation by language.
    #[serde(default)]
    pub localisation: BTreeMap<String, String>,
}

/// On-action dispatch declaration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnActionSpec {
    /// Hook name (`on_startup`, ...).
    pub hook: String,
    /// Game rule selecting between cases.
    pub rule: String,
    /// Cases.
    #[serde(default)]
    pub cases: Vec<OnActionCase>,
}

/// One on-action case.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnActionCase {
    /// Rule option selecting this case.
    pub option: String,
    /// Optional focus tree loaded as the case body.
    #[serde(default)]
    pub tree: Option<String>,
    /// Additional effect calls.
    #[serde(default)]
    pub effects: Vec<EffectSpec>,
}

/// One effect call in a generated block.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EffectSpec {
    /// Effect key.
    pub key: String,
    /// PDX value text (`atom`, `{ ... }` or `"..."`); `yes` when omitted.
    #[serde(default)]
    pub value: Option<String>,
}

/// Explicit localisation entry.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocEntry {
    /// Localisation key.
    pub key: String,
    /// Text.
    pub text: String,
}

/// Gfx sprite declaration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GfxSprite {
    /// Sprite name (`GFX_...`).
    pub name: String,
    /// Texture path (`gfx/interface/....dds`).
    pub texturefile: String,
    /// Optional frame count.
    #[serde(default)]
    pub no_of_frames: Option<u32>,
    /// Optional effect file.
    #[serde(default)]
    pub effect_file: Option<String>,
}

/// State history delta.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StateDelta {
    /// State id.
    pub state: u32,
    /// New owner tag.
    #[serde(default)]
    pub owner: Option<String>,
    /// Cores to add.
    #[serde(default)]
    pub add_core_of: Vec<String>,
    /// Cores to remove.
    #[serde(default)]
    pub remove_core_of: Vec<String>,
    /// Building levels to set or merge inside `history.buildings`.
    #[serde(default)]
    pub buildings: BTreeMap<String, i64>,
    /// Extra statements merged inside `history`.
    #[serde(default)]
    pub history: Vec<EffectSpec>,
    /// Extra statements merged at state root.
    #[serde(default)]
    pub state_fields: Vec<EffectSpec>,
}
