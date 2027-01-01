//! Story-mode behaviour (contract C2): pickups, catching, spec coats, `act` events. Stub from phase 1; phase 3 fills it.

use crate::contract::Item;
use crate::world::World;

/// Pushes the Story items (pickups) of this frame as `(sort key, item)`. Pushes nothing until phase 3.
pub(crate) fn frame_items(_w: &mut World, _items: &mut Vec<(f64, Item)>) {}
