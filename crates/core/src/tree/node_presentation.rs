use serde::{Deserialize, Serialize};

use crate::{NodeDescriptor, NodeRelations, Rect, RelationNodeId};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodePresentation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub states: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub available_actions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Rect>,
    /// The window-relative rectangle a ref stores when the public `bounds`
    /// cannot identify an element. Not part of the output envelope.
    #[serde(skip)]
    pub ref_bounds: Option<Rect>,
    #[serde(default, skip_serializing_if = "is_empty_relations")]
    pub relations: Option<NodeRelations>,
    #[serde(skip)]
    pub(crate) relation_node: Option<RelationNodeId>,
    #[serde(flatten)]
    pub descriptors: NodeDescriptor,
}

fn is_empty_relations(relations: &Option<NodeRelations>) -> bool {
    relations.as_ref().is_none_or(NodeRelations::is_empty)
}
