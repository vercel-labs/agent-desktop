use crate::{AppError, KeyCombo, adapter::PlatformAdapter, commands::combo::ensure_combo_allowed};
use serde_json::Value;

pub struct KeyUpArgs {
    pub combo: String,
    pub force: bool,
}

pub fn execute(args: KeyUpArgs, adapter: &dyn PlatformAdapter) -> Result<Value, AppError> {
    let combo = KeyCombo::parse_normalized(&args.combo)?;
    ensure_combo_allowed(&combo, &args.combo, args.force, adapter)?;
    Err(crate::commands::input_hold_policy::reject(
        "key-up", "press",
    ))
}
