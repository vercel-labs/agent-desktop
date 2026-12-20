use crate::{AdapterError, AppError, KeyCombo, adapter::PlatformAdapter};

/// Refuses `combo` when the platform adapter reports it as dangerous, unless
/// the caller forced it. Whether a combo is dangerous is the adapter's
/// decision (`is_blocked_combo`); core only enforces the verdict and honors
/// the `--force` override, so the calling agent always retains control.
pub fn ensure_combo_allowed(
    combo: &KeyCombo,
    raw: &str,
    force: bool,
    adapter: &dyn PlatformAdapter,
) -> Result<(), AppError> {
    if !force && adapter.is_blocked_combo(combo) {
        return Err(AppError::Adapter(
            AdapterError::policy_denied(format!(
                "Key combo '{raw}' is blocked for safety; pass --force to override"
            ))
            .with_suggestion("Pass --force only if the user asked for this key combo"),
        ));
    }
    Ok(())
}
