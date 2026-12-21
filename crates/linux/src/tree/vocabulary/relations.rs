use agent_desktop_core::refs::ref_alloc::is_ref_able_role_actions;
use agent_desktop_core::tree::roles::is_interactive_role;
use agent_desktop_core::{LocatorField, RelationKind, RelationReadPolicy};

use super::label_read::RelationSet;
use super::roles::role_of;
use super::states::{EXPANDABLE, EXPANDED, INVALID_ENTRY};
use crate::system::display::session_capabilities::SessionCapabilities;
use crate::tree::properties::node_read::is_null_object;
use crate::tree::{RawNode, capabilities::action_names::capabilities_in};

const LABELLED_BY: u32 = 2;
const CONTROLLER_FOR: u32 = 3;
const DESCRIBED_BY: u32 = 18;
const ERROR_MESSAGE: u32 = 21;
const MAX_TARGETS_PER_KIND: usize = 64;

/// A parsed semantic AT-SPI2 relation edge `(kind, (bus_name, object_path))`.
pub(crate) type RawRelationEdge = (RelationKind, (String, String));

/// What a node needs from `GetRelationSet` under the active relation policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RelationSetPlan {
    Skip,
    LabelOnly,
    LabelAndRelations,
}

/// Decides whether `GetRelationSet` is skipped or parsed for labels and semantic edges.
pub(crate) fn plan_relation_set(
    node: &RawNode,
    policy: RelationReadPolicy,
    need_label: bool,
) -> RelationSetPlan {
    use RelationReadPolicy::{Full, None, Selective};
    use RelationSetPlan::{LabelAndRelations, LabelOnly, Skip};
    let has_state = |bit| {
        node.traits
            .states
            .state_bits()
            .is_some_and(|bits| bits.has(bit))
    };
    let flagged = has_state(INVALID_ENTRY) || has_state(EXPANDED) || has_state(EXPANDABLE);
    let interactive_or_actionable = || {
        let role_num = node.traits.role.present()?;
        let role = role_of(
            *role_num,
            &node.traits.states,
            &node.traits.interfaces,
            &node.attributes,
        );
        if is_interactive_role(role.as_str()) {
            return Some(true);
        }
        let actions = capabilities_in(node, &SessionCapabilities::current());
        Some(matches!(
            actions,
            LocatorField::Known(list) if is_ref_able_role_actions(role.as_str(), &list)
        ))
    };
    match (policy, need_label) {
        (None, true) => LabelOnly,
        (Full, _) | (Selective, true) => LabelAndRelations,
        (Selective, false) if flagged && interactive_or_actionable() == Some(true) => {
            LabelAndRelations
        }
        _ => Skip,
    }
}

/// Parses one `GetRelationSet` reply into the first live `LABELLED_BY` target and semantic edges.
pub(crate) fn parse_relation_set(
    relations: RelationSet,
    source_bus: &str,
    include_relations: bool,
) -> (Option<(String, String)>, Vec<RawRelationEdge>) {
    let mut label = None;
    let mut edges = Vec::new();
    let mut counts = [0usize; 3];
    for (raw_kind, targets) in relations {
        let mut live = targets.into_iter().filter_map(|(bus, path)| {
            let bus = if bus.is_empty() {
                source_bus.to_owned()
            } else {
                bus
            };
            let path = path.to_string();
            (!path.is_empty() && !is_null_object(&bus, &path)).then_some((bus, path))
        });
        let (kind, slot) = match (raw_kind, include_relations) {
            (LABELLED_BY, _) if label.is_none() => {
                label = live.next();
                continue;
            }
            (ERROR_MESSAGE, true) => (RelationKind::ErrorMessage, 0),
            (DESCRIBED_BY, true) => (RelationKind::DescribedBy, 1),
            (CONTROLLER_FOR, true) => (RelationKind::Controls, 2),
            _ => continue,
        };
        let room = MAX_TARGETS_PER_KIND.saturating_sub(counts[slot]);
        let before = edges.len();
        edges.extend(live.take(room).map(|target| (kind, target)));
        counts[slot] += edges.len() - before;
    }
    (label, edges)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{Field::Present, properties::node_read::NULL_PATH, test_support::helpers::*};
    use RelationReadPolicy::{Full, None, Selective};
    use RelationSetPlan::{LabelAndRelations, LabelOnly, Skip};

    #[test]
    fn plan_gates_selective_calls_and_parses_single_reply_with_cap() {
        let mut button = read_of(43, "Submit", &["click"]).node;
        assert_eq!(
            plan_relation_set(
                &button,
                None,
                crate::tree::vocabulary::label_read::needs_label(&button)
            ),
            Skip
        );
        assert_eq!(
            plan_relation_set(
                &button,
                Selective,
                crate::tree::vocabulary::label_read::needs_label(&button)
            ),
            Skip
        );
        for state in [INVALID_ENTRY, EXPANDED, EXPANDABLE] {
            button.traits.states = Present(words(&[8, state]));
            assert_eq!(
                plan_relation_set(
                    &button,
                    Selective,
                    crate::tree::vocabulary::label_read::needs_label(&button)
                ),
                LabelAndRelations
            );
        }
        button.properties.name = Present(String::new());
        assert_eq!(
            plan_relation_set(
                &button,
                None,
                crate::tree::vocabulary::label_read::needs_label(&button)
            ),
            LabelOnly
        );
        assert_eq!(
            plan_relation_set(
                &button,
                Selective,
                crate::tree::vocabulary::label_read::needs_label(&button)
            ),
            LabelAndRelations
        );

        let mut panel = read_of(39, "Panel", &[]).node;
        panel.traits.states = Present(words(&[8, INVALID_ENTRY]));
        assert_eq!(
            plan_relation_set(
                &panel,
                Selective,
                crate::tree::vocabulary::label_read::needs_label(&panel)
            ),
            Skip
        );
        assert_eq!(
            plan_relation_set(
                &panel,
                Full,
                crate::tree::vocabulary::label_read::needs_label(&panel)
            ),
            LabelAndRelations
        );
        panel.actions = Present(vec!["click".into()]);
        assert_eq!(
            plan_relation_set(
                &panel,
                Selective,
                crate::tree::vocabulary::label_read::needs_label(&panel)
            ),
            LabelAndRelations
        );

        let target = |bus: &str, path: &str| (bus.to_owned(), path.try_into().unwrap());
        let reply = vec![
            (LABELLED_BY, vec![target("", NULL_PATH), target("", "/lbl")]),
            (CONTROLLER_FOR, vec![target("", "/ctrl")]),
            (DESCRIBED_BY, vec![target(":1.3", "/desc")]),
            (ERROR_MESSAGE, vec![target(":1.4", "/err")]),
            (99, vec![target(":1.5", "/ignored")]),
        ];
        assert_eq!(
            parse_relation_set(reply.clone(), ":1.1", false),
            (Some((":1.1".into(), "/lbl".into())), vec![])
        );
        let (label, edges) = parse_relation_set(reply, ":1.1", true);
        assert_eq!(label, Some((":1.1".into(), "/lbl".into())));
        let summary: Vec<_> = edges
            .iter()
            .map(|(k, (b, p))| (*k, b.as_str(), p.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                (RelationKind::Controls, ":1.1", "/ctrl"),
                (RelationKind::DescribedBy, ":1.3", "/desc"),
                (RelationKind::ErrorMessage, ":1.4", "/err"),
            ]
        );
        let many = (0..80).map(|i| target("", &format!("/d{i}"))).collect();
        let (_, capped) = parse_relation_set(vec![(DESCRIBED_BY, many)], ":1.1", true);
        assert_eq!(
            (capped.len(), capped[63].1.1.as_str()),
            (MAX_TARGETS_PER_KIND, "/d63")
        );
    }
}
