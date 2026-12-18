use std::time::Duration;

use agent_desktop_core::{
    Action, ActionResult, AdapterError, ChainRung, Deadline, DeliveryObservation, DeliveryOutcome,
    DeliverySemantics, ErrorCode, InteractionPolicy, StepMechanism,
};
use zbus::zvariant::Value;

use super::mutation::{
    Phase, WriteKind, WriteReply, deadline_error, effect_not_observed, is_secure, judge_effect,
};
use super::text_write::{self, EDITABLE_TEXT, LiveText, read_only_field, writable};
use super::write_call::{Call, invoke};
use crate::actions::call::Target;
use crate::actions::call::run_semantic_chain;
use crate::actions::scroll::scroll_bus::number;
use crate::system::{PROPERTIES_INTERFACE, within};
use crate::tree::capabilities::action_read::{NodeView, read_node_view};
use crate::tree::interfaces::VALUE_INTERFACE;
use crate::tree::live_read::live_offscreen::toolkit_of;
use crate::tree::properties::toolkit_trust::is_gecko;
use crate::tree::vocabulary::role_numbers::{SPIN_BUTTON, TABLE_CELL, is_numeric_control};
use crate::tree::vocabulary::states::{EDITABLE, READ_ONLY};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    Numeric { spin_button: bool },
    Cell,
    Text,
    Unsupported,
}

fn advertises(interfaces: Option<&[String]>, name: &str) -> Option<bool> {
    interfaces.map(|names| names.iter().any(|advertised| advertised == name))
}

pub(crate) fn text_advertised(interfaces: Option<&[String]>) -> bool {
    advertises(interfaces, EDITABLE_TEXT) != Some(false)
}

pub(crate) fn route(role: Option<u32>, interfaces: Option<&[String]>) -> Route {
    let numeric = role.is_some_and(is_numeric_control);
    if numeric && advertises(interfaces, VALUE_INTERFACE) == Some(true) {
        return Route::Numeric {
            spin_button: role == Some(SPIN_BUTTON),
        };
    }
    if role == Some(TABLE_CELL) && advertises(interfaces, VALUE_INTERFACE) == Some(true) {
        return Route::Cell;
    }
    if text_advertised(interfaces) {
        Route::Text
    } else {
        Route::Unsupported
    }
}

/// The route a write of `text` takes: a cell that advertises editable text as
/// well as a value takes text that is not a number through its text.
pub(crate) fn set_value_route(
    role: Option<u32>,
    interfaces: Option<&[String]>,
    text: &str,
) -> Route {
    let route = route(role, interfaces);
    if route == Route::Cell
        && advertises(interfaces, EDITABLE_TEXT) == Some(true)
        && plan(text, false, None).is_err()
    {
        return Route::Text;
    }
    route
}

pub(crate) struct LiveNumeric<'a> {
    target: &'a Target<'a>,
}

impl LiveNumeric<'_> {
    fn set(&self, value: f64) -> Result<WriteReply, AdapterError> {
        self.target.deadline.ensure_remaining()?;
        invoke(
            self.target,
            Call {
                interface: PROPERTIES_INTERFACE,
                method: "Set",
                body: &(VALUE_INTERFACE, "CurrentValue", Value::from(value)),
                kind: WriteKind::SetProperty,
            },
        )
    }

    fn stored(&self, deadline: Deadline) -> Option<f64> {
        let view = read_node_view(self.target.bus, self.target.handle, deadline).ok()?;
        view.value()?
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    }
}

fn minimum_increment(target: &Target<'_>) -> Option<f64> {
    let connection = target.bus.get(target.deadline).ok()?;
    within(target.deadline, async {
        Ok(number(connection.inner(), target.element, "MinimumIncrement").await)
    })
    .ok()
    .flatten()
}

fn unsupported(action: &str) -> AdapterError {
    AdapterError::new(
        ErrorCode::ActionNotSupported,
        format!("The element has no way to {action} through accessibility"),
    )
    .with_disposition(DeliverySemantics::not_delivered())
}

fn cell_takes_a_number() -> AdapterError {
    AdapterError::new(
        ErrorCode::InvalidArgs,
        "The cell takes a number through its value interface; text has no background route on this cell",
    )
    .with_suggestion("Give a number. Text in this cell needs headed mode, which only the user can request")
    .with_disposition(DeliverySemantics::not_delivered())
}

pub(crate) fn ensure_writable(view: &NodeView) -> Result<(), AdapterError> {
    if writable(view.state(READ_ONLY), view.state(EDITABLE)) {
        Ok(())
    } else {
        Err(read_only_field())
    }
}

pub(crate) fn ensure_toolkit_applies_writes(
    target: &Target<'_>,
    policy: InteractionPolicy,
    action: &str,
) -> Result<(), AdapterError> {
    if is_gecko(&toolkit_of(target.bus, target.element, target.deadline)) {
        return Err(text_write::editable_text_ignored(policy, action));
    }
    Ok(())
}

pub(crate) fn secure_view(view: &NodeView) -> bool {
    is_secure(view.role(), view.tokens(), view.secure())
}

const SET_VALUE_SUGGESTION: &str =
    "Click the field and use type, or check that the field is editable";
const CLEAR_SUGGESTION: &str =
    "Click the field and select its text, or check that the field is editable";
const TYPE_SUGGESTION: &str =
    "Focus the field and retry, or use set-value to replace the whole text";

pub(crate) fn set_value(
    target: &Target<'_>,
    text: &str,
    policy: InteractionPolicy,
) -> Result<ActionResult, AdapterError> {
    let view = target.view()?;
    let action = Action::SetValue(text.to_owned());
    match set_value_route(view.role(), view.interfaces(), text) {
        Route::Unsupported => Err(unsupported("set a value")),
        Route::Numeric { spin_button } => {
            if view.state(READ_ONLY) == Some(true) {
                return Err(unsupported("set a read-only value"));
            }
            let increment = spin_button.then(|| minimum_increment(target)).flatten();
            let plan = plan(text, spin_button, increment)?;
            let port = LiveNumeric { target };
            let mut rungs = write_rungs(&port, plan);
            run_semantic_chain(&action, &mut rungs, target.deadline, SET_VALUE_SUGGESTION)
        }
        Route::Cell => {
            if view.state(EDITABLE) != Some(true) || view.state(READ_ONLY) == Some(true) {
                return Err(unsupported("set a value"));
            }
            let plan = plan(text, false, None).map_err(|_| cell_takes_a_number())?;
            let port = LiveNumeric { target };
            let mut rungs = write_rungs(&port, plan);
            run_semantic_chain(&action, &mut rungs, target.deadline, SET_VALUE_SUGGESTION)
        }
        Route::Text => {
            ensure_writable(&view)?;
            ensure_toolkit_applies_writes(target, policy, action.name())?;
            let port = LiveText { target };
            let mut rungs = text_write::replace_rungs(&port, text, secure_view(&view));
            run_semantic_chain(&action, &mut rungs, target.deadline, SET_VALUE_SUGGESTION)
        }
    }
}

pub(crate) fn clear(
    target: &Target<'_>,
    policy: InteractionPolicy,
) -> Result<ActionResult, AdapterError> {
    let view = target.view()?;
    if !text_advertised(view.interfaces()) {
        return Err(unsupported("clear"));
    }
    ensure_writable(&view)?;
    ensure_toolkit_applies_writes(target, policy, Action::Clear.name())?;
    let port = LiveText { target };
    let mut rungs = text_write::replace_rungs(&port, "", secure_view(&view));
    run_semantic_chain(
        &Action::Clear,
        &mut rungs,
        target.deadline,
        CLEAR_SUGGESTION,
    )
}

pub(crate) fn type_text(
    target: &Target<'_>,
    text: &str,
    policy: InteractionPolicy,
) -> Result<ActionResult, AdapterError> {
    let view = target.view()?;
    if !text_advertised(view.interfaces()) {
        return Err(crate::actions::click::no_semantic_verb(&Action::TypeText(
            String::new(),
        )));
    }
    ensure_writable(&view)?;
    let action = Action::TypeText(text.to_owned());
    ensure_toolkit_applies_writes(target, policy, action.name())?;
    let port = LiveText { target };
    let mut rungs = text_write::insert_rungs(&port, text, secure_view(&view));
    run_semantic_chain(&action, &mut rungs, target.deadline, TYPE_SUGGESTION)
}

pub(crate) const VALUE_LABEL: &str = "Value.CurrentValue";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Plan {
    pub(crate) value: f64,
    pub(crate) readback_proves_commit: bool,
}

fn invalid(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::InvalidArgs, message)
        .with_disposition(DeliverySemantics::not_delivered())
}

fn whole(number: f64) -> bool {
    number.fract() == 0.0
}

pub(crate) fn plan(
    request: &str,
    spin_button: bool,
    increment: Option<f64>,
) -> Result<Plan, AdapterError> {
    let value = request
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| invalid("The value is not a finite number"))?;
    let increment = increment.filter(|step| *step > 0.0);
    Ok(Plan {
        value,
        readback_proves_commit: whole(value) || !spin_button || increment.is_some(),
    })
}

fn agrees(stored: f64, requested: f64) -> bool {
    agent_desktop_core::value_matches("slider", &requested.to_string(), Some(&stored.to_string()))
}

const VALUE_SETTLE: Duration = Duration::from_millis(100);
const VALUE_POLL: Duration = Duration::from_millis(10);

fn numeric_write_ignored() -> AdapterError {
    effect_not_observed(
        "The control still reports its old value after the write",
        "Check the current value before trying another input",
    )
}

fn read_only() -> AdapterError {
    AdapterError::new(
        ErrorCode::ActionNotSupported,
        "The control does not accept a value write",
    )
    .with_suggestion("Operate the control with click or key presses instead")
    .with_disposition(DeliverySemantics::not_delivered())
}

pub(crate) fn numeric_verdict(
    plan: Plan,
    reply: WriteReply,
    before: Option<f64>,
    deadline: Deadline,
    mut read: impl FnMut(Deadline) -> Option<f64>,
) -> Result<DeliveryOutcome, AdapterError> {
    if reply == WriteReply::Absent {
        return Err(read_only());
    }
    if !plan.readback_proves_commit {
        return Ok(DeliveryOutcome::Delivered(DeliveryObservation::Unread));
    }
    let settle = deadline.capped(VALUE_SETTLE);
    let mut last = None;
    let observed = settle.poll_until(
        VALUE_SETTLE,
        VALUE_POLL,
        || {
            let budget = if last.is_some() { settle } else { deadline };
            if !budget.is_expired() {
                last = read(budget).or(last);
            }
            judge_effect(
                &plan.value,
                before.as_ref(),
                last.as_ref(),
                |a, b| agrees(*a, *b),
                numeric_write_ignored,
            )
        },
        Result::is_ok,
    );
    deadline
        .ensure_remaining()
        .map_err(|error| deadline_error(error, Phase::InFlight))?;
    observed.map(DeliveryOutcome::Delivered)
}

pub(crate) fn write_rungs<'a>(live: &'a LiveNumeric<'a>, plan: Plan) -> Vec<ChainRung<'a>> {
    let write = move || {
        let deadline = live.target.deadline;
        let before = live.stored(deadline);
        let reply = live.set(plan.value)?;
        numeric_verdict(plan, reply, before, deadline, |budget| live.stored(budget))
    };
    vec![ChainRung {
        label: VALUE_LABEL,
        effects: &[],
        mechanism: StepMechanism::SemanticApi,
        run: Box::new(write),
    }]
}

#[cfg(test)]
#[path = "numeric_write_tests.rs"]
mod numeric_write_tests;

#[cfg(test)]
#[path = "value_write_tests.rs"]
mod tests;
