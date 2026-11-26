//! `version` command.

use std::io::Write;

use super::Command;
use crate::error::CliError;
use crate::render;

pub(super) struct Version;

impl Command for Version {
    fn run(&self, out: &mut dyn Write, _err: &mut dyn Write) -> Result<i32, CliError> {
        render::line(out, format!("typepdx {}", env!("CARGO_PKG_VERSION")));
        Ok(0)
    }
}
