use crate::{AppError, KeyCombo, adapter::PlatformAdapter, commands::combo::ensure_combo_allowed};
use serde_json::Value;

pub struct KeyDownArgs {
    pub combo: String,
    pub force: bool,
}

pub fn execute(args: KeyDownArgs, adapter: &dyn PlatformAdapter) -> Result<Value, AppError> {
    let combo = KeyCombo::parse_normalized(&args.combo)?;
    ensure_combo_allowed(&combo, &args.combo, args.force, adapter)?;
    Err(crate::commands::input_hold_policy::reject(
        "key-down", "press",
    ))
}
