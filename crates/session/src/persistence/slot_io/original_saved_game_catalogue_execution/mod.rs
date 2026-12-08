use super::super::original_profile_save_locations::OriginalProfileSaveLocations;
use bevy::{
    prelude::*,
    tasks::{block_on, poll_once, IoTaskPool, Task},
};
use openzt2_game_assets::original_saved_game_source::OriginalSavedGameSources;
use openzt2_game_data::AssetId;
use openzt2_interface_state::persistence::{
    profile_types::{ProfileOptions, ProfileSelected},
    save_slot_types::{LoadSaveSlotCatalogue, SaveSlotCatalogue, SaveSlotCatalogueReady},
    saved_game_source_types::OriginalSavedGameCatalogueFailed,
};

#[derive(Component)]
pub(in crate::persistence) struct OriginalSavedGameCatalogueTask {
    profile: AssetId,
    reload_requested: bool,
    task: Task<
        Result<
            super::original_saved_game_catalogue_reading::OriginalSavedGameCatalogueRead,
            String,
        >,
    >,
}

pub(in crate::persistence) fn begin_original_saved_game_catalogue_loading(
    mut commands: Commands,
    mut requests: MessageReader<LoadSaveSlotCatalogue>,
    mut selected: MessageReader<ProfileSelected>,
    profile: Res<ProfileOptions>,
    locations: Res<OriginalProfileSaveLocations>,
    sources: Option<Res<OriginalSavedGameSources>>,
    mut tasks: Query<&mut OriginalSavedGameCatalogueTask>,
    mut failures: MessageWriter<OriginalSavedGameCatalogueFailed>,
) {
    // Consume the entire request batch and coalesce refreshes received while
    // a scan is running. A same-profile request can mean new saves appeared.
    let requested = (requests.read().count() != 0) | (selected.read().count() != 0);
    if !requested {
        return;
    }
    if !tasks.is_empty() {
        for mut task in &mut tasks {
            task.reload_requested = true;
        }
        return;
    }
    let Some(sources) = sources.as_deref().cloned() else {
        failures.write(OriginalSavedGameCatalogueFailed {
            reason: "original saved-game source is unavailable".into(),
        });
        return;
    };
    let locations = (*locations).clone();
    commands.spawn(OriginalSavedGameCatalogueTask {
        profile: profile.profile_identifier,
        reload_requested: false,
        task: IoTaskPool::get().spawn(async move {
            super::original_saved_game_catalogue_reading::read_original_saved_game_catalogue(
                &locations, &sources,
            )
            .map_err(|error| error.to_string())
        }),
    });
}

pub(in crate::persistence) fn complete_original_saved_game_catalogue_loading(
    mut commands: Commands,
    mut tasks: Query<(Entity, &mut OriginalSavedGameCatalogueTask)>,
    profile: Res<ProfileOptions>,
    mut catalogue: ResMut<SaveSlotCatalogue>,
    mut ready: MessageWriter<SaveSlotCatalogueReady>,
    mut reload: MessageWriter<LoadSaveSlotCatalogue>,
    mut failures: MessageWriter<OriginalSavedGameCatalogueFailed>,
    archives: Option<Res<openzt2_game_assets::asset_source::AssetArchives>>,
) {
    let classic = archives.as_ref().is_some_and(|archives| archives.is_classic_edition());
    for (entity, mut task) in &mut tasks {
        let Some(result) = block_on(poll_once(&mut task.task)) else {
            continue;
        };
        commands.entity(entity).despawn();
        if task.reload_requested || task.profile != profile.profile_identifier {
            reload.write(LoadSaveSlotCatalogue);
            continue;
        }
        match result {
            Ok(result) => {
                catalogue.original_saved_game_records = result.records;
                for reason in result.failures {
                    // A legacy save may have a different container layout. It
                    // must not prevent a new zoo from being started.
                    if classic && reason.ends_with("saved zoo has no save context") {
                        warn!(%reason, "skipping unsupported classic saved zoo; original file retained");
                    } else {
                        failures.write(OriginalSavedGameCatalogueFailed { reason });
                    }
                }
                ready.write(SaveSlotCatalogueReady);
            }
            Err(reason) => {
                failures.write(OriginalSavedGameCatalogueFailed { reason });
            }
        }
    }
}
