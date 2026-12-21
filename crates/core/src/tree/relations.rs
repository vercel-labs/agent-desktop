use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;
use std::hash::Hash;

/// Semantic cross-node accessibility relation kinds emitted on snapshot nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelationKind {
    ErrorMessage,
    DescribedBy,
    Controls,
}

/// Stable per-walk identifier for a platform accessibility element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RelationNodeId(pub u32);

/// Platform-observed identity and outgoing relation edges captured on one node.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObservedRelations {
    pub node_id: Option<RelationNodeId>,
    pub edges: Vec<(RelationKind, RelationNodeId)>,
}

impl ObservedRelations {
    /// Appends one edge, dropping self-edges and duplicate `(kind, target)` pairs.
    pub fn push(&mut self, kind: RelationKind, target: RelationNodeId) {
        if self.node_id == Some(target) {
            return;
        }
        let edge = (kind, target);
        if !self.edges.contains(&edge) {
            self.edges.push(edge);
        }
    }
}

/// Assigns stable per-walk ids to platform accessibility elements.
#[derive(Debug)]
pub struct RelationIds<K> {
    ids: HashMap<K, RelationNodeId>,
    next_id: u32,
}

impl<K> Default for RelationIds<K> {
    fn default() -> Self {
        Self {
            ids: HashMap::new(),
            next_id: 0,
        }
    }
}

impl<K: Eq + Hash> RelationIds<K> {
    /// Interns `node` and each target key, returning the node's observed relations.
    pub fn observe(
        &mut self,
        node: K,
        edges: impl IntoIterator<Item = (RelationKind, K)>,
    ) -> ObservedRelations {
        let mut observed = ObservedRelations::default();
        let Some(node_id) = self.id_for(node) else {
            return observed;
        };
        observed.node_id = Some(node_id);
        for (kind, target_key) in edges {
            if let Some(target_id) = self.id_for(target_key) {
                observed.push(kind, target_id);
            }
        }
        observed
    }

    fn id_for(&mut self, key: K) -> Option<RelationNodeId> {
        if let Some(&existing) = self.ids.get(&key) {
            return Some(existing);
        }
        self.next_id = self.next_id.checked_add(1)?;
        let id = RelationNodeId(self.next_id);
        self.ids.insert(key, id);
        Some(id)
    }
}

/// Controls whether a platform adapter reads cross-node accessibility relations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RelationReadPolicy {
    #[default]
    None,
    Selective,
    Full,
}

/// One resolved relation target: either a snapshot ref or inlined text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RelationEntry {
    Ref(String),
    Text(String),
}

impl RelationEntry {
    /// Returns true when `raw` matches the local `@eN` or snapshot-qualified ref syntax.
    pub fn is_ref_token(raw: &str) -> bool {
        crate::refs::ref_token::is_local_ref(raw)
            || crate::refs::ref_token::validate_ref_token(raw).is_ok()
    }
}

impl Serialize for RelationEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Ref(id) => serializer.serialize_str(id),
            Self::Text(text) if Self::is_ref_token(text) => {
                serializer.serialize_str(&format!("\"{text}\""))
            }
            Self::Text(text) => serializer.serialize_str(text),
        }
    }
}

impl<'de> Deserialize<'de> for RelationEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(if Self::is_ref_token(&raw) {
            Self::Ref(raw)
        } else {
            Self::Text(raw)
        })
    }
}

/// Compact semantic relation edges serialized under `NodePresentation.relations`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRelations {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_message: Vec<RelationEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub described_by: Vec<RelationEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<RelationEntry>,
}

impl NodeRelations {
    /// Returns true when every relation list is empty.
    pub fn is_empty(&self) -> bool {
        self.error_message.is_empty() && self.described_by.is_empty() && self.controls.is_empty()
    }

    /// Appends one resolved entry to the list for `kind`, skipping duplicates.
    pub fn push(&mut self, kind: RelationKind, entry: RelationEntry) {
        let slot = match kind {
            RelationKind::ErrorMessage => &mut self.error_message,
            RelationKind::DescribedBy => &mut self.described_by,
            RelationKind::Controls => &mut self.controls,
        };
        if !slot.contains(&entry) {
            slot.push(entry);
        }
    }

    /// Qualifies every local `@eN` ref entry with `snapshot_id`, leaving text untouched.
    pub fn qualify_refs(&mut self, snapshot_id: &str) {
        let lists = [
            &mut self.error_message,
            &mut self.described_by,
            &mut self.controls,
        ];
        for entry in lists.into_iter().flatten() {
            if let RelationEntry::Ref(id) = entry
                && crate::refs::ref_token::is_local_ref(id)
            {
                *id = crate::refs::ref_token::qualify_ref_id(snapshot_id, id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NodePresentation;
    use RelationEntry::{Ref, Text};
    use RelationKind::{Controls, DescribedBy, ErrorMessage};

    #[test]
    fn relation_ids_deduplicate_keys_and_drop_self_edges() {
        let mut ids = RelationIds::default();
        let observed = ids.observe(
            "input",
            [
                (ErrorMessage, "input"),
                (ErrorMessage, "banner"),
                (ErrorMessage, "banner"),
                (DescribedBy, "banner"),
            ],
        );
        let banner = ids.observe("banner", []);
        assert_eq!(observed.edges.len(), 2);
        assert_eq!(observed.edges[0], (ErrorMessage, banner.node_id.unwrap()));
        assert_eq!(observed.edges[1], (DescribedBy, banner.node_id.unwrap()));
    }

    #[test]
    fn relations_omit_when_empty_qualify_refs_and_quote_ref_shaped_text() {
        let empty = NodePresentation {
            relations: Some(NodeRelations::default()),
            ..Default::default()
        };
        assert!(
            serde_json::to_value(&empty)
                .unwrap()
                .get("relations")
                .is_none()
        );

        let mut relations = NodeRelations::default();
        for (kind, entry) in [
            (ErrorMessage, Ref("@e1".into())),
            (ErrorMessage, Text("@e1".into())),
            (DescribedBy, Text("@s10:e2".into())),
            (Controls, Ref("@s10:e3".into())),
        ] {
            relations.push(kind, entry);
        }
        relations.qualify_refs("s99");

        let json = serde_json::to_value(NodePresentation {
            relations: Some(relations),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            json["relations"],
            serde_json::json!({
                "error_message": ["@s99:e1", "\"@e1\""],
                "described_by": ["\"@s10:e2\""],
                "controls": ["@s10:e3"],
            })
        );

        for (input, expected) in [("@e7", "\"@e7\""), ("@user invalid", "@user invalid")] {
            let encoded = serde_json::to_string(&Text(input.into())).unwrap();
            assert_eq!(
                serde_json::from_str::<RelationEntry>(&encoded).unwrap(),
                Text(expected.into())
            );
        }
    }
}
