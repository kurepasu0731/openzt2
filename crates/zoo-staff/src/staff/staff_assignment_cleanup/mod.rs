use bevy::prelude::*;

use openzt2_world_state::world_spawn::world_membership_types::WorldMember;

use super::{staff_assignment_types::StaffAssignment, staff_employment_types::Staff};

/// Removes dead or cross-world relationships from the canonical assignment component.
///
/// Assignment targets are restrictions, not ownership handles. Deleting an
/// area or target makes the worker generally available again.
pub(crate) fn clear_assignments_to_despawned_world_entities(
    mut staff_assignments: Query<(&mut StaffAssignment, &WorldMember), With<Staff>>,
    world_entities: Query<&WorldMember>,
) {
    for (mut staff_assignment, staff_world) in &mut staff_assignments {
        let invalid = |entity| world_entities.get(entity).map_or(true, |world| world.root != staff_world.root);
        if staff_assignment
            .area
            .is_some_and(invalid)
        {
            staff_assignment.area = None;
        }
        if staff_assignment
            .target
            .is_some_and(invalid)
        {
            staff_assignment.target = None;
        }
    }
}
