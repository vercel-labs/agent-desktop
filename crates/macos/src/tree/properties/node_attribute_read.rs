use crate::tree::NodeAttrs;
use crate::tree::properties::node_attribute_status::NodeAttributeStatus;
use crate::tree::properties::node_identifiers::NodeIdentifiers;

pub(crate) struct NodeAttributeRead {
    pub(crate) attrs: NodeAttrs,
    pub(crate) identifiers: NodeIdentifiers,
    pub(crate) metrics: super::node_attribute_metrics::NodeAttributeMetrics,
    pub(crate) status: NodeAttributeStatus,
}

impl NodeAttributeRead {
    /// A read whose batch failed as a whole, so every attribute is unknown.
    pub(crate) fn failed(
        error: i32,
        requested_count: u64,
        deadline_exhausted: bool,
        batch_reads: u64,
    ) -> Self {
        let mut status = NodeAttributeStatus::default();
        status.record_batch_error(error);
        Self {
            attrs: NodeAttrs::default(),
            identifiers: NodeIdentifiers::from_fields(
                agent_desktop_core::LocatorField::Unknown,
                agent_desktop_core::LocatorField::Unknown,
            ),
            metrics: super::node_attribute_metrics::NodeAttributeMetrics {
                batch_reads,
                requested_count,
                fallback_reads: 0,
                settable_reads: 0,
                deadline_exhausted,
            },
            status,
        }
    }
}
