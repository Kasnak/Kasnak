//! The built-in machine list is data (MA-01, `data/machines.json`). The profiles that were built
//! in before keep every id and every value the stitches depend on (D-45):
//! `fixtures/machines-before-data.json` is `builtin_machines()` as it was in code. Research may
//! add hoops, mark hoops included / optional and fill the optional fields (class, heads, speed,
//! cap, sources); every original hoop id keeps its size and shape. Only Pfaff creative 1.5 has a
//! new default hoop (Q-05: its real hoops come first, the unconfirmed 120 × 115 stays as legacy).

use kasnak_core::MachineProfile;
use kasnak_core::defaults::{builtin_machines, machine_by_id};
use std::collections::HashSet;

#[test]
fn original_machines_keep_their_ids_values_and_hoops() {
    let before: Vec<MachineProfile> =
        serde_json::from_str(include_str!("fixtures/machines-before-data.json")).expect("fixture");
    let now = builtin_machines();
    assert_eq!(now[0].id, before[0].id, "the default machine stays first");
    for (i, old) in before.iter().enumerate() {
        assert_eq!(now[i].id, old.id, "original machines stay first and in order");
        let m = machine_by_id(&old.id).unwrap_or_else(|| panic!("{} is still built in", old.id));
        for h in &old.hoops {
            let n =
                m.hoops.iter().find(|x| x.id == h.id).unwrap_or_else(|| panic!("{}: hoop {}", old.id, h.id));
            assert_eq!(
                (n.width, n.height, n.shape),
                (h.width, h.height, h.shape),
                "{}: hoop {}",
                old.id,
                h.id
            );
        }
        if old.id != "pfaff-creative-1.5" {
            assert_eq!(m.hoops[0].id, old.hoops[0].id, "{}: same default hoop", old.id);
        }
        let core = |p: &MachineProfile| MachineProfile {
            hoops: Vec::new(),
            notes: String::new(),
            class: None,
            heads: None,
            speed: None,
            cap: false,
            sources: Vec::new(),
            unverified: false,
            ..p.clone()
        };
        assert_eq!(core(&m), core(old), "{}: stitch limits, trims and formats unchanged", old.id);
    }
    // Q-05: creative 1.5 comes with the Master Hoop 240 × 150; 120 × 115 is kept for old designs.
    let c = machine_by_id("pfaff-creative-1.5").unwrap();
    assert_eq!((c.hoops[0].id.as_str(), c.hoops[0].included), ("creative-240x150", Some(true)));
    assert!(c.hoops.last().is_some_and(|h| h.id == "creative-120x115" && h.legacy));
}

#[test]
fn machine_ids_are_unique() {
    let mut seen = HashSet::new();
    for m in builtin_machines() {
        assert!(seen.insert(m.id.clone()), "machine id {} twice", m.id);
    }
}
