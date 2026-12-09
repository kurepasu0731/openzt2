use std::{collections::{BTreeMap, BTreeSet}, path::Path};

use bevy::prelude::*;
use openzt2_game_data::{
    audio::{AudioCue, AudioDocument, AudioUsage, AudioVariant, VARIANT_CUE_REFERENCE},
    AssetId,
};

use crate::asset_source::AssetArchives;

use super::{audio_asset_types::{AudioAsset, AudioAssets}, source::xml::cue_id};

fn path_belongs_to_audio_document_family(path: &Path) -> bool {
    let path = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    path.starts_with("config/sound")
        || path.starts_with("entities/sound/")
        || path.starts_with("ui/sound/")
        || path.starts_with("world/sound/")
        || path.starts_with("world/soundtags/")
        || path.starts_with("world/ambients/")
        || path == "ai/ambientsmgr.xml"
}

pub(super) fn refresh_audio_assets_from_archive_overlay(
    archives: Res<AssetArchives>,
    server: Res<AssetServer>,
    mut index: ResMut<AudioAssets>,
) {
    let revision = archives.revision();
    if index.revision == Some(revision) {
        return;
    }
    index.handles = archives
        .resolved_paths()
        .1
        .iter()
        .cloned()
        .filter(|path| path_belongs_to_audio_document_family(path))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        })
        .map(|path| server.load::<AudioAsset>(path))
        .collect();
    index.cues.clear();
    index.classic_fallback = None;
    index.stages.clear();
    index.soundscapes.clear();
    index.allowed_entities.clear();
    index.mixer = None;
    index.ambient = None;
    index.water = None;
    index.crowd = None;
    index.dirty = true;
    index.revision = Some(revision);
}

pub(super) fn index_loaded_audio_assets(
    mut events: MessageReader<AssetEvent<AudioAsset>>,
    archives: Res<AssetArchives>,
    server: Res<AssetServer>,
    assets: Res<Assets<AudioAsset>>,
    mut index: ResMut<AudioAssets>,
) {
    if events
        .read()
        .any(|event| !matches!(event, AssetEvent::Unused { .. }))
    {
        index.dirty = true;
    }
    if !index.dirty
        || index.handles.iter().any(|handle| {
            !matches!(
                server.get_load_state(handle.id()),
                Some(bevy::asset::LoadState::Loaded | bevy::asset::LoadState::Failed(_))
            )
        })
    {
        return;
    }
    let mut cues = BTreeMap::new();
    let mut stages = BTreeMap::new();
    let mut soundscapes = BTreeMap::new();
    let mut allowed_entities = BTreeMap::new();
    let mut mixer = None;
    let mut ambient = None;
    let mut water = None;
    let mut crowd = None;
    let biome_directories = index
        .handles
        .iter()
        .filter_map(|handle| assets.get(handle))
        .flat_map(|asset| &asset.document.soundscape_biomes)
        .map(|biome| {
            (
                biome.directory.trim_end_matches('/').to_ascii_lowercase(),
                biome.biome,
            )
        })
        .collect::<BTreeMap<_, _>>();
    for handle in &index.handles {
        let Some(asset) = assets.get(handle) else {
            continue;
        };
        let directory_biome = server.get_path(handle.id()).and_then(|path| {
            path.path().parent().and_then(|directory| {
                biome_directories
                    .get(
                        &directory
                            .to_string_lossy()
                            .replace('\\', "/")
                            .to_ascii_lowercase(),
                    )
                    .copied()
            })
        });
        asset.document.cues.iter().for_each(|cue| {
            cues.insert(cue.id, handle.clone());
        });
        asset.document.stages.iter().for_each(|stage| {
            stages.insert(stage.id, handle.clone());
        });
        asset
            .document
            .soundscape_contents
            .iter()
            .enumerate()
            .for_each(|(soundscape_index, soundscape)| {
                let biome = directory_biome.unwrap_or(soundscape.biome);
                soundscapes.insert(biome, (handle.clone(), soundscape_index));
            });
        asset
            .document
            .soundscape_allowed_entities
            .iter()
            .for_each(|allowed| {
                allowed_entities.insert(allowed.biome, handle.clone());
            });
        if asset.document.mixer.is_some() {
            mixer = Some(handle.clone());
        }
        if asset.document.ambient.is_some() {
            ambient = Some(handle.clone());
        }
        if asset.document.water.is_some() {
            water = Some(handle.clone());
        }
        if asset.document.crowd.is_some() {
            crowd = Some(handle.clone());
        }
    }
    let mut missing = BTreeSet::new();
    for asset in index.handles.iter().filter_map(|handle| assets.get(handle)) {
        for cue in &asset.document.cues {
            for variant in &cue.variants {
                if variant.flags & VARIANT_CUE_REFERENCE != 0
                    && !cues.contains_key(&variant.source_id)
                {
                    missing.insert(variant.source_id);
                }
            }
        }
    }
    let fallback = if archives.is_classic_edition() {
        classic_footstep_fallback(&missing, &|path| {
            archives
                .resolve_audio_reference(Path::new("entities/sound/animals_shared.xml"), path)
                .map(|path| path.to_string_lossy().replace('\\', "/"))
        })
    } else {
        None
    };
    for asset in index.handles.iter().filter_map(|handle| assets.get(handle)) {
        for cue in &asset.document.cues {
            for variant in &cue.variants {
                if variant.flags & VARIANT_CUE_REFERENCE != 0
                    && !cues.contains_key(&variant.source_id)
                    && !fallback.as_ref().is_some_and(|fallback| {
                        fallback.document.cues.iter().any(|cue| cue.id == variant.source_id)
                    })
                {
                    warn!(
                        cue = cue.name,
                        referenced_cue = variant.source,
                        "Audio cue is unavailable; this variant cannot play"
                    );
                }
            }
        }
    }
    index.cues = cues;
    index.classic_fallback = fallback;
    index.stages = stages;
    index.soundscapes = soundscapes;
    index.allowed_entities = allowed_entities;
    index.mixer = mixer;
    index.ambient = ambient;
    index.water = water;
    index.crowd = crowd;
    index.dirty = false;
}

/// Classic Ibex/Jaguar documents refer to six generic footstep tags that
/// have no factory in the base archives. Use the installed shared animal
/// paw recordings of the corresponding surface and intensity as an explicit
/// compatibility approximation, not as a claim about original mixing.
/// Authored tags (including mods) always take precedence, and a missing
/// recording remains unresolved rather than creating a silent fake cue.
fn classic_footstep_fallback(
    missing: &BTreeSet<AssetId>,
    resolve: &impl Fn(&str) -> Option<String>,
) -> Option<AudioAsset> {
    let mut cues = Vec::new();
    let mut clip_paths = BTreeMap::new();
    for (size, intensity) in [("medium", "Soft"), ("large", "Hard")] {
        for (surface, recording) in [("grass", "Grass"), ("dirt", "Dirt"), ("snow", "Snow")] {
            let name = format!("{size}_footstep_{surface}");
            let id = cue_id(&name);
            if !missing.contains(&id) {
                continue;
            }
            let variants = ["A", "B"]
                .into_iter()
                .filter_map(|suffix| {
                    let authored = format!(
                        "entities/units/animals/shared/sound/Animal_Paw{recording}_{intensity}{suffix}.wav"
                    );
                    let source = resolve(&authored)?;
                    let source_id = AssetId::from_virtual_path(&source);
                    clip_paths.insert(source_id, source.clone().into_boxed_str());
                    Some(AudioVariant {
                        source_id,
                        source,
                        weight: 1.0,
                        gain: [1.0, 1.0],
                        pitch: [1.0, 1.0],
                        delay_seconds: [0.0, 0.0],
                        distance: Some([4.0, 50.0]),
                        soften_gain: 1.0,
                        filter_layer: String::new(),
                        flags: 0,
                    })
                })
                .collect::<Vec<_>>();
            if variants.is_empty() {
                continue;
            }
            info!(cue = name, "Using installed classic shared footstep compatibility fallback");
            cues.push(AudioCue {
                id,
                name,
                usage: AudioUsage::Effect,
                variants,
            });
        }
    }
    if cues.is_empty() {
        return None;
    }
    Some(AudioAsset {
        document: AudioDocument { cues, ..Default::default() },
        clip_paths: clip_paths.into_iter().collect::<Vec<_>>().into_boxed_slice(),
    })
}

#[cfg(test)]
mod classic_footstep_fallback_tests {
    use super::*;

    #[test]
    fn restores_only_missing_tags_with_existing_surface_and_intensity_recordings() {
        let missing = BTreeSet::from([
            cue_id("medium_footstep_grass"),
            cue_id("large_footstep_snow"),
            cue_id("unrelated"),
        ]);
        let fallback = classic_footstep_fallback(&missing, &|path| {
            path.ends_with("A.wav").then(|| path.to_owned())
        }).unwrap();
        assert_eq!(fallback.document.cues.len(), 2);
        for (name, recording) in [
            ("medium_footstep_grass", "Animal_PawGrass_SoftA.wav"),
            ("large_footstep_snow", "Animal_PawSnow_HardA.wav"),
        ] {
            let cue = fallback.document.cues.iter().find(|cue| cue.id == cue_id(name)).unwrap();
            assert_eq!(cue.variants.len(), 1);
            assert!(cue.variants[0].source.ends_with(recording));
            assert_eq!(cue.variants[0].flags & VARIANT_CUE_REFERENCE, 0);
        }
        assert_eq!(fallback.clip_paths.len(), 2);
        assert!(classic_footstep_fallback(&missing, &|_| None).is_none());
        assert!(classic_footstep_fallback(&BTreeSet::new(), &|path| Some(path.to_owned())).is_none());
    }
}
