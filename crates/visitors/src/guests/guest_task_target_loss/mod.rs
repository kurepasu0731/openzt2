//! A guest's task fails when the object it targets is gone.

use bevy::prelude::*;
use openzt2_world_state::world_spawn::world_membership_types::WorldMember;
use openzt2_world_state::world_spawn::world_entity_crating::WorldEntityIsCrated;

use openzt2_zoo_state::animal_behavior::behavior_task_failure_transition::mark_behavior_task_for_failure_and_stop_navigation;
use openzt2_zoo_state::behavior_task_execution_types::BehaviorTaskExecutionState;
use openzt2_zoo_state::behavior_task_execution_types::PendingBehaviorTaskFailure;

use super::guest_simulation_types::Guest;

/// A stand sold or undone under a guest walking to it, queueing at it or
/// buying from it ends that task through its authored failure branch, so the
/// guest neither pays nor waits on a target that no longer exists and is free
/// to choose another task.
pub(super) fn fail_guest_tasks_whose_target_is_gone(
    guests: Query<
        (Entity, &BehaviorTaskExecutionState, &WorldMember),
        (With<Guest>, Without<PendingBehaviorTaskFailure>),
    >,
    entities: Query<&WorldMember, Without<WorldEntityIsCrated>>,
    mut commands: Commands,
) {
    for (guest, task, world) in &guests {
        let Some(target) = task.target() else {
            continue;
        };
        if target != guest && !entities.get(target).is_ok_and(|target_world| target_world.root == world.root) {
            debug!(
                ?guest,
                ?target,
                "guest task target is gone or no longer accessible in this world; failing the task"
            );
            mark_behavior_task_for_failure_and_stop_navigation(guest, &mut commands);
        }
    }
}

#[cfg(test)]
mod classic_guest_task_target_tests {
    use super::*;
    use openzt2_game_assets::behavior::behavior_asset_types::BehaviorDocumentAsset;
    use openzt2_game_data::AssetId;
    use openzt2_zoo_state::behavior_task_execution_types::BehaviorTaskExecutionPhase;

    #[test]
    fn guest_task_rejects_cross_world_crated_and_missing_targets() {
        for case in 0..4 {
            let mut app = App::new();
            app.add_systems(Update, fail_guest_tasks_whose_target_is_gone);
            let root = app.world_mut().spawn_empty().id();
            let other = app.world_mut().spawn_empty().id();
            let target = app.world_mut().spawn(WorldMember { root: if case == 1 { other } else { root } }).id();
            if case == 2 {
                app.world_mut().entity_mut(target).insert(WorldEntityIsCrated);
            } else if case == 3 {
                app.world_mut().despawn(target);
            }
            let guest = app.world_mut().spawn((
                Guest, WorldMember { root },
                BehaviorTaskExecutionState {
                    execution_id: 1,
                    program: AssetId::from_key("test:guest"),
                    target: Some(target),
                    document: Handle::<BehaviorDocumentAsset>::default(),
                    declaration: 0,
                    phase: BehaviorTaskExecutionPhase::Execution,
                    action: 0, repetitions: 0, next_action_tick: 0,
                    object: None, interaction_slot: None, stack: Default::default(),
                },
            )).id();
            app.update();
            assert_eq!(app.world().get::<PendingBehaviorTaskFailure>(guest).is_some(), case != 0);
        }
    }
}
