//! ECS audio playback driven by per-document audio assets.
use openzt2_zoo_state::audio::audio_environment_types;
use openzt2_zoo_state::audio::audio_playback_message_types;

mod ambient_audio_emitter_playback;
mod audio_cue_playback;
mod audio_cue_resolution;
mod audio_player_spawning;
mod audio_settings_projection;
mod audio_soundscape_playback;
mod audio_stage_playback_projection;
mod audio_stop_request_execution;
mod crowd_audio_playback;
mod deferred_audio_playback_start;
mod deterministic_audio_sampling;
mod direct_audio_clip_playback;
mod main_menu_music_playback;
mod water_audio_stage_projection;

use bevy::prelude::*;

use ambient_audio_emitter_playback::play_changed_allowed_ambient_audio_emitters;
use audio_cue_playback::execute_audio_cue_playback_requests;
use audio_playback_message_types::{
    PlayAudioClip, PlayAudioCue, PlayPositionedAudioCue, StopAudioCue,
};
use audio_settings_projection::project_changed_audio_settings_into_live_audio_sinks;
use audio_soundscape_playback::{
    advance_audio_soundscape_cue_schedules,
    project_changed_audio_soundscapes_into_playback_and_schedules,
};
use audio_stage_playback_projection::project_changed_audio_stages_into_playback_requests;
use audio_stop_request_execution::execute_audio_stop_requests;
use deferred_audio_playback_start::start_deferred_audio_playback_after_delays_finish;
use direct_audio_clip_playback::execute_direct_audio_clip_playback_requests;
use water_audio_stage_projection::project_changed_water_regions_and_tanks_into_audio_stages;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        // Rodio quiets a spatial sound with the square of its distance in
        // units. One unit of 30 m keeps a sound full within 30 m of the
        // camera and a quarter as loud at 60 m.
        // One rolloff for every sound; the authored `mindist` and
        // `maxdist` of each would need a rolloff of our own.
        app.insert_resource(bevy::audio::DefaultSpatialScale(
            bevy::audio::SpatialScale::new(1.0 / 30.0),
        ));
        app.add_message::<openzt2_zoo_state::construction::construction_transaction_types::ConstructionCommitted>()
            .add_message::<PlayAudioCue>()
            .add_message::<PlayPositionedAudioCue>()
            .add_message::<PlayAudioClip>()
            .add_message::<StopAudioCue>()
            .add_systems(
                Update,
                (
                    project_changed_water_regions_and_tanks_into_audio_stages,
                    project_changed_audio_stages_into_playback_requests,
                    project_changed_audio_soundscapes_into_playback_and_schedules,
                    advance_audio_soundscape_cue_schedules,
                    crowd_audio_playback::project_current_crowd_into_audio_playback,
                    play_changed_allowed_ambient_audio_emitters,
                    main_menu_music_playback::play_main_menu_music_when_audio_is_ready,
                    execute_audio_stop_requests,
                    audio_cue_playback::forward_positioned_audio_cue_playback_requests,
                    play_committed_object_placement_sound,
                    execute_audio_cue_playback_requests,
                    execute_direct_audio_clip_playback_requests,
                    start_deferred_audio_playback_after_delays_finish,
                    project_changed_audio_settings_into_live_audio_sinks,
                )
                    .chain()
                    .after(
                        openzt2_world_state::application_schedule::WaterPresentationSet::Rendering,
                    ),
            );
    }
}


/// The native UI sound manager defines the generic placement cue. Use the
/// completed construction event, not preview creation or domain application:
/// the latter can still be rolled back if another domain rejects the edit.
fn play_committed_object_placement_sound(
    mut committed: MessageReader<openzt2_zoo_state::construction::construction_transaction_types::ConstructionCommitted>,
    edits: Query<&openzt2_zoo_state::placement::placement_transaction_types::PreparedObjectPlacementEdit>,
    mut requests: MessageWriter<PlayAudioCue>,
) {
    use openzt2_zoo_state::placement::placement_transaction_types::PreparedObjectPlacementEditMutationKind;
    let mut played = bevy::platform::collections::HashSet::new();
    for commit in committed.read() {
        if !played.insert(commit.transaction) {
            continue;
        }
        if !edits.get(commit.transaction).is_ok_and(|edit| {
            edit.mutations.iter().any(|mutation| matches!(mutation.mutation,
                PreparedObjectPlacementEditMutationKind::Create | PreparedObjectPlacementEditMutationKind::Relocate))
        }) {
            continue;
        }
        requests.write(PlayAudioCue {
            cue: openzt2_game_data::AssetId::from_key("audio-cue:placement"),
            emitter: None,
            selection: commit.transaction.to_bits(),
            priority: 0,
            force_looped: false,
        });
    }
}

#[cfg(test)]
mod classic_placement_sound_tests {
    use super::*;
    use openzt2_zoo_state::{
        construction::construction_transaction_types::ConstructionCommitted,
        economy::money_types::Money,
    };

    #[test]
    fn unrelated_construction_does_not_emit_object_placement_sound() {
        let mut app = App::new();
        app.add_message::<ConstructionCommitted>()
            .add_message::<PlayAudioCue>()
            .add_systems(Update, play_committed_object_placement_sound);
        // An unrelated (e.g. terrain-only) transaction has no object edit.
        let unrelated = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(ConstructionCommitted {
            transaction: unrelated, cost: Money(0), screen_position: Vec2::ZERO,
        });
        app.update();
        assert!(app.world().resource::<Messages<PlayAudioCue>>().is_empty());
        use openzt2_zoo_state::placement::placement_transaction_types::{
            PreparedObjectPlacementEdit, PreparedObjectPlacementMutation, PreparedObjectPlacementEditMutationKind,
        };
        let placement = app.world_mut().spawn(PreparedObjectPlacementEdit {
            mutations: vec![PreparedObjectPlacementMutation {
                entity: openzt2_world_state::world_spawn::persistent_id_types::PersistentId(1),
                definition: openzt2_game_data::AssetId::default(),
                transform: Transform::IDENTITY, cells: Box::new([]), previous_transform: None,
                previous_cells: Box::new([]), mutation: PreparedObjectPlacementEditMutationKind::Create,
                applied_entity: None, preview: None, prefab: Handle::default(),
            }].into_boxed_slice(),
        }).id();
        for _ in 0..2 {
            app.world_mut().write_message(ConstructionCommitted {
                transaction: placement, cost: Money(0), screen_position: Vec2::ZERO,
            });
        }
        app.update();
        assert_eq!(app.world().resource::<Messages<PlayAudioCue>>().len(), 1);
    }
}
