//! The watch: tweaks the user turned on that Windows has since turned back,
//! as a large Windows update often does.

use std::collections::HashSet;

use crate::journal::Journal;

/// The tweaks the journal says should be on: those whose last entry in a run
/// that was not rolled back turned them on. Entries that are not catalog
/// tweaks (startup items, DNS) are included too; the caller looks only at
/// the ids it knows.
pub fn expected_on(journal: &Journal) -> HashSet<String> {
    let mut on = HashSet::new();
    for entry in journal.sessions.iter().filter(|session| !session.reverted).flat_map(|session| &session.entries) {
        if entry.on {
            on.insert(entry.tweak.clone());
        } else {
            on.remove(&entry.tweak);
        }
    }
    on
}