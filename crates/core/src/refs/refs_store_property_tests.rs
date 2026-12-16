//! Durability properties of the ref store across random operation sequences,
//! canonical ref-token round trips, and native ids that only encode a position.

use super::latest_snapshot::LatestSnapshot;
use super::{MAX_SAVED_SNAPSHOTS, PRUNE_LOW_WATER, RefStore};
use crate::adapter::{minimal_accessibility_node, minimal_ref_entry};
use crate::refs::ref_identity::ref_positional_id::{mark_positional_native_ids, positional_flags};
use crate::refs::ref_token::{qualify_ref_id, resolve_ref_target, validate_ref_token};
use crate::refs::refs_test_support::TempDir;
use crate::refs::{RefMap, validate_snapshot_id};

const STEPS: usize = 150;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut state = self.0;
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        self.0 = state;
        state
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next_u64() % bound as u64) as usize
    }
}

fn entry(name: &str) -> crate::RefEntry {
    minimal_ref_entry("button", Some(name))
}

fn store() -> (TempDir, RefStore) {
    let dir = TempDir::new();
    let store = RefStore {
        base_dir: dir.path().join("state"),
        allow_legacy_migration: false,
        snapshot_ttl: None,
    };
    (dir, store)
}

type Recorded = Vec<(String, Vec<String>, bool)>;

struct Session {
    recorded: Recorded,
    latest: Option<String>,
    issued: usize,
}

impl Session {
    fn new() -> Self {
        Self {
            recorded: Vec::new(),
            latest: None,
            issued: 0,
        }
    }

    fn save(&mut self, store: &RefStore) {
        self.issued += 1;
        let names = vec![format!("Entry {}", self.issued)];
        let mut map = RefMap::new();
        map.allocate(entry(&names[0]));
        let id = store.save_new_snapshot(&map).expect("saves");
        validate_snapshot_id(&id).expect("valid id");
        self.latest = Some(id.clone());
        self.recorded.push((id, names, true));
    }

    fn alive(&self, rng: &mut Rng) -> Option<usize> {
        let live: Vec<usize> = (0..self.recorded.len())
            .filter(|i| self.recorded[*i].2)
            .collect();
        (!live.is_empty()).then(|| live[rng.below(live.len())])
    }

    fn pointer_index(&self) -> Option<usize> {
        let latest = self.latest.as_deref()?;
        self.recorded.iter().position(|s| s.0 == latest)
    }

    fn verify_loaded(&self, store: &RefStore, index: usize, step: usize) {
        let (id, names, _) = &self.recorded[index];
        let map = store.load_snapshot(id).expect("loads");
        map.validate().expect("valid");
        assert_eq!(map.len(), names.len(), "step {step}: {id} count");
        for (position, name) in names.iter().enumerate() {
            let key = format!("@e{}", position + 1);
            let kept = map.get(&key).and_then(|e| e.identity.name.as_deref());
            assert_eq!(kept, Some(name.as_str()), "step {step}: {id} {key}");
        }
    }

    fn verify(&self, store: &RefStore, rng: &mut Rng, step: usize) {
        assert_eq!(store.latest_snapshot_id().unwrap(), self.latest, "pointer");
        for _ in 0..self.recorded.len().min(5) {
            let index = rng.below(self.recorded.len());
            let id = &self.recorded[index].0;
            if store.load_snapshot(id).is_ok() {
                self.verify_loaded(store, index, step);
                continue;
            }
            let missing = store.load_snapshot(id).unwrap_err();
            assert_eq!(missing.code(), "SNAPSHOT_NOT_FOUND", "step {step}: {id}");
        }
        if let Some(index) = self.pointer_index()
            && self.recorded[index].2
        {
            self.verify_loaded(store, index, step);
        }
        let state = store.read_latest_snapshot().expect("latest reads");
        if let LatestSnapshot::Present {
            snapshot_id,
            ref_count,
        } = state
        {
            let map = store.load_snapshot(&snapshot_id).expect("latest loads");
            assert_eq!(ref_count, map.len(), "step {step}: count");
        }
        if let Ok(map) = store.load_latest() {
            map.validate().expect("latest is valid");
        }
    }

    fn swap(&mut self, store: &RefStore, rng: &mut Rng, step: usize) {
        let Some(index) = self.alive(rng) else { return };
        let (id, names, _) = self.recorded[index].clone();
        let stale = rng.below(3) == 0;
        let expected = if stale {
            entry("A name this snapshot never held")
        } else {
            entry(&names[0])
        };
        if !stale {
            self.issued += 1;
        }
        let name = format!("Entry {}", self.issued);
        let swap = |map: &mut RefMap| Ok(map.allocate(entry(&name)));
        let swapped = store.update_existing_snapshot(&id, "@e1", &expected, swap);
        match swapped {
            Ok((assigned, written)) => {
                assert!(!stale, "step {step}: a stale swap was accepted");
                assert_eq!(written.len(), names.len() + 1, "step {step}: write");
                assert!(written.get(&assigned).is_some(), "step {step}: new ref");
                self.recorded[index].1.push(name);
            }
            Err(error) if error.code() == "SNAPSHOT_NOT_FOUND" => self.recorded[index].2 = false,
            Err(error) if stale => {
                assert_eq!(error.code(), "STALE_REF", "step {step}: stale refused");
                self.verify_loaded(store, index, step);
            }
            Err(error) => panic!("step {step}: a fresh swap failed: {error:?}"),
        }
    }

    fn delete(&mut self, store: &RefStore, rng: &mut Rng, step: usize) {
        let wanted = self.pointer_index().filter(|_| rng.below(2) == 0);
        let Some(index) = wanted.or_else(|| self.alive(rng)) else {
            return;
        };
        let id = self.recorded[index].0.clone();
        let victim = store.base_dir().join("snapshots").join(&id);
        let removed = std::fs::remove_dir_all(&victim);
        let gone = |e: std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
        assert!(removed.is_ok() || removed.is_err_and(gone), "step {step}");
        self.recorded[index].2 = false;
        let missing = store.load_snapshot(&id).expect_err("deleted");
        assert_eq!(missing.code(), "SNAPSHOT_NOT_FOUND", "step {step}: {id}");
        if self.latest.as_deref() == Some(id.as_str()) {
            let state = store.read_latest_snapshot().expect("latest reads");
            assert_eq!(state, LatestSnapshot::Absent, "step {step}: dangling");
        }
    }

    fn sweep(&mut self, store: &RefStore) {
        let snapshots = store.base_dir().join("snapshots");
        let count = || std::fs::read_dir(&snapshots).map_or(0, |entries| entries.count());
        while count() < MAX_SAVED_SNAPSHOTS {
            self.save(store);
        }
        assert_eq!(count(), MAX_SAVED_SNAPSHOTS, "seeded to the cap");
        self.save(store);
        let kept = count();
        assert!(kept <= PRUNE_LOW_WATER + 1, "the prune kept {kept}");
        let mut present = 0;
        for snapshot in &self.recorded {
            present += usize::from(store.load_snapshot(&snapshot.0).is_ok());
        }
        assert!(present < self.recorded.len(), "nothing was pruned");
        let newest = self.latest.clone().expect("seeded");
        assert!(
            store.load_snapshot(&newest).is_ok(),
            "prune kept the latest"
        );
        store.prune_old_snapshots_unlocked(&newest).expect("sweep");
        assert_eq!(count(), kept, "a sweep below the cap is a no-op");
    }
}

#[test]
fn random_operation_sequences_keep_every_surviving_snapshot_intact() {
    let (_dir, store) = store();
    let mut rng = Rng::new(0x600d_5eed);
    let mut session = Session::new();
    let mut pruned = false;
    for step in 0..STEPS {
        match rng.below(12) {
            0..=4 => session.save(&store),
            5..=7 => session.swap(&store, &mut rng, step),
            8 | 9 => session.delete(&store, &mut rng, step),
            10 if !pruned => {
                session.sweep(&store);
                pruned = true;
            }
            _ => {}
        }
        session.verify(&store, &mut rng, step);
    }
    assert!(pruned, "the sequence never reached the retention sweep");
    for index in 0..session.recorded.len() {
        let id = &session.recorded[index].0;
        if session.recorded[index].2 && store.load_snapshot(id).is_ok() {
            session.verify_loaded(&store, index, STEPS);
        }
    }
}

#[test]
fn canonical_ref_tokens_round_trip_and_malformed_ones_are_refused() {
    let mut rng = Rng::new(0x00ab_cdef_1234);
    for _ in 0..520 {
        let length = 3 + rng.below(18);
        let mut snapshot_id = String::new();
        for _ in 0..length {
            let alphabet = ['s', '-', '_'];
            let character = match rng.below(4) {
                0..=2 => alphabet[rng.below(3)],
                _ => char::from(b'0' + rng.below(10) as u8),
            };
            snapshot_id.push(character);
        }
        let number = 1 + (rng.next_u64() % u64::from(u32::MAX));
        let local = format!("@e{number}");
        let qualified = format!("@{snapshot_id}:e{number}");
        assert_eq!(qualify_ref_id(&snapshot_id, &local), qualified);
        let resolved = resolve_ref_target(&qualified).expect("resolves");
        assert_eq!(resolved, (snapshot_id, local));
        assert_eq!(qualify_ref_id(&resolved.0, &resolved.1), qualified);
        assert!(validate_ref_token(&qualified).is_ok());
    }
    for malformed in [
        "",
        "@",
        "@e1",
        "@e14",
        "@s1:e1",
        "@:e1",
        "@s8f3k2p9:e0",
        "@s8f3k2p9:e",
        "@s8f3k2p9:1",
        "@s8f3k2p9:e1x",
        "@s8f3k2p9:e-1",
        "@s8f3k2p9:e 1",
        "@s8f3k2p9:e1 ",
        "s8f3k2p9:e1",
        "@../e1",
        "@s8f3k2p9/../e1",
        "@s8f3k2p9:e1/../e2",
        "@latest:e0",
        "@s8f3k2p9:@s8f3k2p9:e7",
        "@s8f3k2p9:e99999999999",
        "@s8f3k2p9:e4294967296",
        "@s8f3k2p9:e1:e2",
        "@s8f3k2p9:e01",
        "@s8f3k2p9:e007",
        "@s8f3k2p9:e+1",
        "..",
        "@s8f3k2p9:..",
    ] {
        let error = resolve_ref_target(malformed).expect_err(malformed);
        assert_eq!(error.code(), "INVALID_ARGS", "{malformed:?}");
        assert!(validate_ref_token(malformed).is_err(), "{malformed:?}");
    }
}

#[test]
fn positional_native_ids_are_flagged_and_real_ids_survive() {
    let mut rng = Rng::new(0x9999_1111);
    const COLLECTION: &[&str] = &["option", "treeitem", "row", "cell"];
    const IDENTITY: &[&str] = &["button", "link", "tab", "menuitem", "group"];
    for case in 0..320 {
        let mut rows: Vec<(String, Option<String>, bool)> = Vec::new();
        let mut used: Vec<&str> = Vec::new();
        for _ in 0..1 + rng.below(3) {
            let spare: Vec<&str> = COLLECTION
                .iter()
                .copied()
                .filter(|role| !used.contains(role))
                .collect();
            if spare.is_empty() || rng.below(3) == 0 {
                let role = IDENTITY[rng.below(IDENTITY.len())].to_string();
                for index in 0..2 + rng.below(3) {
                    rows.push((role.clone(), Some((1_000 + index).to_string()), false));
                }
                continue;
            }
            let role = spare[rng.below(spare.len())];
            used.push(role);
            let count = 1 + rng.below(4);
            let ordinal = rng.below(3);
            let noisy = rng.below(2);
            for index in 0..count {
                let positional = count >= 2 && ordinal < 2;
                let id = match ordinal {
                    0 => Some(index.to_string()),
                    1 => Some((index + 1).to_string()),
                    _ if noisy == 0 => Some(format!("0{}", index + 1)),
                    _ if noisy == 1 && index % 2 == 0 => None,
                    _ => Some((500 + index * 7).to_string()),
                };
                rows.push((role.to_string(), id, positional));
            }
        }
        let evidence: Vec<(&str, Option<&str>)> = rows
            .iter()
            .map(|(role, id, _)| (role.as_str(), id.as_deref()))
            .collect();
        let flags = positional_flags(&evidence);
        assert_eq!(flags.len(), rows.len(), "case {case}: one flag per sibling");
        let mut nodes: Vec<crate::AccessibilityNode> = rows
            .iter()
            .map(|(role, id, _)| node(role, id.as_deref()))
            .collect();
        mark_positional_native_ids(&mut nodes);
        for (index, (_, id, positional)) in rows.iter().enumerate() {
            assert_eq!(flags[index], *positional, "case {case}: sibling {index}");
            let flagged = nodes[index].identity.native_id_is_positional;
            assert_eq!(flagged, *positional, "case {case}: node {index} {id:?}");
        }
    }
}

fn node(role: &str, native_id: Option<&str>) -> crate::AccessibilityNode {
    let mut node = minimal_accessibility_node(role, "");
    node.identity.native_id = native_id.map(|value| crate::ElementIdentifier {
        kind: crate::IdentifierKind::AutomationId,
        value: value.into(),
    });
    node
}
