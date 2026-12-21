use agent_desktop_core::{
    AdapterError, LocatorStats, ObservationRequest, ObservedRelations, RelationIds,
    RelationReadPolicy,
};
use rustc_hash::FxHashSet;

pub(crate) struct TraversalArena {
    pub(crate) stats: LocatorStats,
    pub(crate) ancestors: FxHashSet<usize>,
    pub(crate) structurally_complete: bool,
    pub(crate) native_content_observed: bool,
    owned_handles: u64,
    relations: Option<RelationIds<Vec<u8>>>,
}

impl TraversalArena {
    pub(crate) fn new(request: &ObservationRequest) -> Self {
        let read_relations = request.observation_mode.relations != RelationReadPolicy::None;
        Self {
            stats: LocatorStats::default(),
            ancestors: FxHashSet::default(),
            structurally_complete: true,
            native_content_observed: false,
            owned_handles: 0,
            relations: read_relations.then(RelationIds::default),
        }
    }

    pub(crate) fn add_handles(&mut self, count: usize) {
        self.owned_handles = self
            .owned_handles
            .saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        self.stats.traversal.peak_handles_owned = self
            .stats
            .traversal
            .peak_handles_owned
            .max(self.owned_handles);
    }

    pub(crate) fn drop_handles(&mut self, count: usize) {
        self.owned_handles = self
            .owned_handles
            .saturating_sub(u64::try_from(count).unwrap_or(u64::MAX));
    }

    pub(crate) fn reads_relations(&self) -> bool {
        self.relations.is_some()
    }

    pub(crate) fn observe_relations(
        &mut self,
        element: &crate::tree::AXElement,
        read: &super::node_read::NodeRead,
    ) -> ObservedRelations {
        let Some(ids) = self.relations.as_mut() else {
            return ObservedRelations::default();
        };
        let role = read.evidence.role.known().map(String::as_str).unwrap_or("");
        crate::tree::properties::relations::observe_node(
            ids,
            element,
            read.raw_token.as_deref(),
            role,
            read.attrs.subrole.as_deref(),
            &read.raw_relations,
        )
    }

    pub(crate) fn mark_incomplete(&mut self) {
        self.structurally_complete = false;
    }

    pub(crate) fn finish(self) -> Result<LocatorStats, AdapterError> {
        if self.owned_handles != 0 {
            return Err(AdapterError::internal(format!(
                "observation retained {} native handles",
                self.owned_handles
            )));
        }
        Ok(self.stats)
    }
}
