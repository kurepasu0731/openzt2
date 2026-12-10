use bevy::prelude::*;

use openzt2_game_assets::effect::ParticleEffectDocumentAsset;
use openzt2_game_assets::effect::SpawnCompleteParticleEffectDocument;
use openzt2_game_assets::effect::StopParticleEffectsAttachedToEntity;
use openzt2_zoo_state::audio::audio_playback_message_types::PlayAudioCue;
use openzt2_zoo_state::audio::audio_playback_message_types::PlayPositionedAudioCue;

use crate::animation_playback::authored_animation_text_action_execution_context::AuthoredAnimationAudioAndEffectTextActionExecutionContext;

impl AuthoredAnimationAudioAndEffectTextActionExecutionContext<'_, '_> {
    fn particle_effect_asset(&self, path: &str) -> Handle<ParticleEffectDocumentAsset> {
        self.asset_server
            .load(path.replace('\\', "/").to_ascii_lowercase())
    }
    // Only the observed classic one-shot dictionary key is intercepted.
    // Explicit low-quality empty rules are successful no-effect results.
    fn queue_classic_dictionary_effect(&mut self, path: &str, transform: Transform) -> bool {
        if !path.eq_ignore_ascii_case("biomefx") {
            return false;
        }
        let Some(archives) = self.archives.as_deref().filter(|archives| archives.is_classic_edition()) else {
            return false;
        };
        let Ok(root) = self.world_roots.single() else {
            return true;
        };
        let surface = self.sound_resolution.terrain_surface(transform.translation);
        let biome = surface.map(|(biome, _, _)| biome);
        let water = surface.is_some_and(|(_, _, water)| water.is_some());
        if let Some((scene, lifetime)) = self.classic_particle_dictionary.resolve(
            archives, &self.asset_server, self.graphics.as_deref(), biome, water,
        ) {
            if !matches!(self.asset_server.get_load_state(scene.id()), Some(bevy::asset::LoadState::Failed(_))) {
                super::classic_particle_dictionary::queue_one_shot(
                    &mut self.commands, root, scene, lifetime, transform,
                );
            }
        }
        true
    }

    pub(super) fn play_authored_animation_sound(
        &mut self,
        animation_playback_controller_entity: Entity,
        event_time_milliseconds: u32,
        audio_cue_name: &str,
        audio_loops: bool,
        update_audio_position: bool,
        terrain_sound: bool,
    ) {
        let Ok(transform) = self.transforms.get(animation_playback_controller_entity) else {
            return;
        };
        let position = transform.translation();
        let Some(cue) = self.sound_resolution.resolve(
            animation_playback_controller_entity,
            position,
            audio_cue_name,
            terrain_sound,
        ) else {
            debug!(entity = ?animation_playback_controller_entity, cue = audio_cue_name,
                terrain_sound, "animation sound has no matching audio cue");
            return;
        };
        // Clip-local timestamps repeat every loop and across animals.
        // Mix in event order and emitter identity so weighted variants,
        // pitch and gain do not always choose the same sample.
        *self.sound_sequence = self.sound_sequence.wrapping_add(1);
        let selection = animation_sound_selection(
            *self.sound_sequence,
            animation_playback_controller_entity.to_bits(),
            event_time_milliseconds,
        );
        if update_audio_position {
            self.audio_messages.write(PlayAudioCue {
                cue,
                emitter: Some(animation_playback_controller_entity),
                selection,
                priority: 128,
                force_looped: audio_loops,
            });
        } else {
            self.positioned_audio_messages
                .write(PlayPositionedAudioCue {
                    cue,
                    world_position: position,
                    selection,
                    priority: 128,
                    force_looped: audio_loops,
                    listener_above_water: true,
                    listener_below_water: true,
                    admission: None,
                });
        }
    }

    pub(super) fn run_authored_animation_particle_system(
        &mut self,
        effect_target_entity: Entity,
        effect_asset_path: &str,
        uniform_scale: f32,
        use_rotation: bool,
        use_z_rotation: bool,
    ) {
        let Ok(target) = self.transforms.get(effect_target_entity) else {
            return;
        };
        let mut transform = target.compute_transform();
        transform.scale *= uniform_scale;
        transform.rotation = if use_rotation {
            transform.rotation
        } else if use_z_rotation {
            let forward = transform.rotation * Vec3::Z;
            Quat::from_rotation_y(forward.x.atan2(forward.z))
        } else {
            Quat::IDENTITY
        };
        if self.queue_classic_dictionary_effect(effect_asset_path, transform) {
            return;
        }
        let particle_effect_asset = self.particle_effect_asset(effect_asset_path);
        self.effect_messages
            .write(SpawnCompleteParticleEffectDocument {
                particle_effect_asset,
                parent_entity: None,
                inherit_parent_rotation: true,
                effect_transform: transform,
                manual_particle_count: 0,
            });
    }

    pub(super) fn attach_authored_animation_particle_system(
        &mut self,
        effect_target_entity: Entity,
        effect_asset_path: &str,
        use_target_rotation: bool,
        uniform_scale: f32,
    ) {
        let particle_effect_asset = self.particle_effect_asset(effect_asset_path);
        self.effect_messages
            .write(SpawnCompleteParticleEffectDocument {
                particle_effect_asset,
                parent_entity: Some(effect_target_entity),
                inherit_parent_rotation: use_target_rotation,
                effect_transform: Transform::from_scale(Vec3::splat(uniform_scale)),
                manual_particle_count: 0,
            });
    }

    pub(super) fn run_authored_animation_presentation_effect(
        &mut self,
        effect_target_entity: Entity,
        effect_asset_path: &str,
        attach_to_target: bool,
        water_vertical_offset: Option<f32>,
        disable_distance_culling: bool,
    ) {
        let Ok(target) = self.transforms.get(effect_target_entity) else {
            return;
        };
        let target = target.compute_transform();
        let position = target.translation;
        if !disable_distance_culling
            && !openzt2_zoo_state::terrain::terrain_world_sampling::terrain_chunk_at(
                &self.terrain_index,
                position.xz(),
            )
            .and_then(|chunk| self.terrain_chunks.get(chunk).ok())
            .is_some_and(|visibility| visibility.get())
        {
            return;
        }
        if !attach_to_target && water_vertical_offset.is_none()
            && self.queue_classic_dictionary_effect(effect_asset_path, target)
        {
            return;
        }
        let water = if let Some(offset) = water_vertical_offset {
            let Some(region) = super::animation_water_effect_binding::resolve_water_effect_region(
                position,
                &self.water_memberships,
                &self.water_regions,
                &self.terrain_assets,
            ) else {
                return;
            };
            Some(
                super::animation_water_effect_binding::AnimationWaterEffect {
                    region,
                    offset,
                    target: attach_to_target.then_some(effect_target_entity),
                },
            )
        } else {
            None
        };
        let request = SpawnCompleteParticleEffectDocument {
            particle_effect_asset: self.particle_effect_asset(effect_asset_path),
            parent_entity: attach_to_target.then_some(effect_target_entity),
            inherit_parent_rotation: true,
            effect_transform: if attach_to_target {
                Transform::IDENTITY
            } else {
                target
            },
            manual_particle_count: 0,
        };
        let entity = openzt2_game_assets::effect::effect_instance_spawning_and_preparation::spawn_complete_particle_effect_document(
            &mut self.commands, &request,
        );
        if let Some(water) = water {
            if let Some(source) = self.water_regions.get(water.region) {
                if let Some(height) = self
                    .terrain_assets
                    .get(source.terrain())
                    .and_then(|terrain| source.surface_height(terrain))
                {
                    self.commands
                        .entity(entity)
                        .insert((water, water.plane(height)));
                }
            }
        }
    }

    pub(super) fn stop_authored_animation_effects_attached_to_target(
        &mut self,
        effect_target_entity: Entity,
        effect_asset_path: &str,
    ) {
        let effect_asset = self.particle_effect_asset(effect_asset_path).id();
        self.stop_effect_messages
            .write(StopParticleEffectsAttachedToEntity {
                attached_entity: effect_target_entity,
                effect_asset: Some(effect_asset),
            });
    }
}

fn animation_sound_selection(sequence: u64, emitter: u64, clip_time_ms: u32) -> u64 {
    // SplitMix64 finalizer; spread small counters across every bit used by
    // downstream deterministic variant and gain/pitch sampling.
    let mut value = sequence.wrapping_add(emitter.rotate_left(32))
        .wrapping_add(u64::from(clip_time_ms).rotate_left(17));
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod classic_animation_sound_selection_tests {
    use super::*;

    #[test]
    fn repeating_animation_event_varies_selection_deterministically() {
        let first = animation_sound_selection(1, 100, 240);
        assert_eq!(first, animation_sound_selection(1, 100, 240));
        assert_ne!(first, animation_sound_selection(2, 100, 240));
        assert_ne!(first, animation_sound_selection(1, 101, 240));
        let samples = (1..=32).map(|sequence| animation_sound_selection(sequence, 100, 240) >> 62)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(samples.len(), 4);
    }
}
