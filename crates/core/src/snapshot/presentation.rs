//! The snapshot response state machine. A request fixes the output format and
//! optional delta baseline; one observation event moves the request state to
//! its terminal body, so a response cannot be presented twice.

use crate::AppError;
use crate::snapshot::{SnapshotResult, since::Baseline, text};
use serde_json::{Value, json};

/// The two presentation formats a snapshot request can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotFormat {
    Json,
    Text,
}

impl SnapshotFormat {
    pub fn from_text_flag(text: bool) -> Self {
        if text { Self::Text } else { Self::Json }
    }

    /// Refuses the text view against a delta baseline: a delta carries no tree.
    pub fn validate_delta(self, has_delta: bool) -> Result<(), AppError> {
        if self == Self::Text && has_delta {
            return Err(AppError::invalid_input_with_suggestion(
                "--text cannot be combined with --since",
                "Run snapshot --text for the text view, or snapshot --since <SNAPSHOT_ID> for the JSON delta.",
            ));
        }
        Ok(())
    }
}

/// The delta application event a baseline-backed request accepts.
pub trait SnapshotDelta {
    fn apply(&self, result: &SnapshotResult, body: &mut Value);
}

impl SnapshotDelta for Baseline {
    fn apply(&self, result: &SnapshotResult, body: &mut Value) {
        Baseline::apply(self, result, body);
    }
}

/// Extra evidence a selector wait adds to a presented snapshot body.
#[derive(Debug, Clone, Copy, Default)]
pub struct PresentationTiming<'a> {
    pub elapsed_ms: Option<u128>,
    pub matched_selector: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Requested,
    Presented,
}

/// One snapshot response in flight.
pub struct SnapshotPresentation<'a> {
    format: SnapshotFormat,
    baseline: Option<&'a dyn SnapshotDelta>,
    state: State,
}

impl<'a> SnapshotPresentation<'a> {
    /// Validates the request before any observation runs.
    pub fn request(
        format: SnapshotFormat,
        baseline: Option<&'a dyn SnapshotDelta>,
    ) -> Result<Self, AppError> {
        format.validate_delta(baseline.is_some())?;
        Ok(Self {
            format,
            baseline,
            state: State::Requested,
        })
    }

    /// Presents a complete snapshot observation, in the requested format or as
    /// a delta when the request carried a baseline.
    pub fn on_snapshot(
        &mut self,
        result: &SnapshotResult,
        timing: PresentationTiming<'_>,
    ) -> Result<Value, AppError> {
        self.require_requested()?;
        let mut body = body_for(result, timing);
        if let Some(baseline) = self.baseline {
            baseline.apply(result, &mut body);
            self.finish();
            return Ok(body);
        }
        match self.format {
            SnapshotFormat::Json => {
                body["tree"] = serde_json::to_value(&result.tree)?;
                self.finish();
            }
            SnapshotFormat::Text => {
                body["format"] = json!("text");
                body["text"] = json!(text::render(&result.tree));
                self.finish();
            }
        }
        Ok(body)
    }

    /// Presents a selector wait whose target was absent: no tree exists, so
    /// the body is the absence report in every format.
    pub fn on_absent(
        &mut self,
        elapsed_ms: u128,
        matched_selector: &str,
    ) -> Result<Value, AppError> {
        self.require_requested()?;
        if self.baseline.is_some() {
            return Err(AppError::Internal(
                "an absent target cannot present a delta baseline".into(),
            ));
        }
        self.finish();
        Ok(json!({
            "matched_selector": matched_selector,
            "gone": true,
            "target_absent": true,
            "elapsed_ms": elapsed_ms,
        }))
    }

    fn require_requested(&self) -> Result<(), AppError> {
        match self.state {
            State::Requested => Ok(()),
            State::Presented => Err(AppError::Internal(
                "the snapshot presentation already consumed its observation".into(),
            )),
        }
    }

    fn finish(&mut self) {
        self.state = State::Presented;
    }
}

fn body_for(result: &SnapshotResult, timing: PresentationTiming<'_>) -> Value {
    let ref_count = result.refmap.len();
    tracing::debug!(refs = ref_count, "tree: snapshot complete");
    let mut body = json!({
        "app": result.owner.app_name(),
        "ref_count": ref_count,
        "snapshot_id": result.snapshot_id,
        "complete": result.complete && result.identity_unproven.is_none(),
    });
    if let Some(window) = result.owner.window() {
        body["window"] = json!({ "id": window.id, "title": window.title });
    }
    if !result.complete {
        body["truncated"] = json!(true);
        body["nodes_observed"] = json!(result.nodes_observed);
    }
    if let Some(reason) = &result.identity_unproven {
        body["identity_unproven"] = json!(true);
        body["identity_unproven_reason"] = json!(reason);
    }
    if let Some(ms) = timing.elapsed_ms {
        body["elapsed_ms"] = json!(ms);
    }
    if let Some(selector) = timing.matched_selector {
        body["matched_selector"] = json!(selector);
    }
    body
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
