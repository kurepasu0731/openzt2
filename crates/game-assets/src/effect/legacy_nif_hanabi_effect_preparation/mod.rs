//! Converts legacy NIF particle records to a Hanabi effect asset.

use bevy::prelude::*;
use bevy_hanabi::prelude::{
    AccelModifier, Attribute, BoxedModifier, ColorOverLifetimeModifier,
    EffectAsset as HanabiEffectAsset, ExprWriter, Gradient, ModifierContext, OrientMode,
    OrientModifier, RenderModifier, ScalarType, SetAttributeModifier, SetColorModifier,
    SetSizeModifier, SizeOverLifetimeModifier, SpawnerSettings, ValueType, VectorType,
};
use openzt2_game_data::particle::legacy_nif_particle_effect::{
    LegacyNifParticleEffect, LegacyNifParticleModifier,
};

use super::hanabi_custom_particle_modifiers::{
    PlaneCollisionParticleUpdateModifier, PointGravityParticleUpdateModifier,
};

pub(super) fn prepare_legacy_nif_particle_effect_as_hanabi_effect_asset(
    legacy_nif_particle_effect: &LegacyNifParticleEffect,
) -> HanabiEffectAsset {
    let expression_writer = ExprWriter::new();
    let randomized_initial_position =
        (expression_writer.rand(ValueType::Vector(VectorType::VEC3F)) * expression_writer.lit(2.0)
            - expression_writer.lit(Vec3::ONE))
            * expression_writer.lit(legacy_particle_random_extents(legacy_nif_particle_effect.start_random));
    let randomized_particle_lifetime = expression_writer
        .lit(legacy_nif_particle_effect.lifetime_seconds[0])
        + expression_writer.rand(ScalarType::Float)
            * expression_writer.lit(
                legacy_nif_particle_effect.lifetime_seconds[1]
                    - legacy_nif_particle_effect.lifetime_seconds[0],
            );
    let horizontal_direction_radians = legacy_nif_particle_effect.horizontal_direction;
    let vertical_direction_radians = legacy_nif_particle_effect.vertical_direction;
    let central_velocity_direction = Vec3::new(
        horizontal_direction_radians.sin() * vertical_direction_radians.cos(),
        vertical_direction_radians.sin(),
        horizontal_direction_radians.cos() * vertical_direction_radians.cos(),
    );
    let randomized_angular_spread = expression_writer.rand(ValueType::Vector(VectorType::VEC3F))
        - expression_writer.lit(Vec3::splat(0.5));
    let randomized_velocity_direction = (expression_writer.lit(central_velocity_direction)
        + randomized_angular_spread
            * expression_writer.lit(Vec3::new(
                legacy_nif_particle_effect.horizontal_angle,
                legacy_nif_particle_effect.vertical_angle,
                legacy_nif_particle_effect.horizontal_angle,
            )))
    .normalized();
    let randomized_initial_speed = expression_writer.lit(legacy_nif_particle_effect.speed[0])
        + expression_writer.rand(ScalarType::Float)
            * expression_writer
                .lit(legacy_nif_particle_effect.speed[1] - legacy_nif_particle_effect.speed[0]);
    let mut initialization_modifiers: Vec<BoxedModifier> = vec![
        Box::new(SetAttributeModifier::new(
            Attribute::POSITION,
            randomized_initial_position.expr(),
        )),
        Box::new(SetAttributeModifier::new(
            Attribute::LIFETIME,
            randomized_particle_lifetime.expr(),
        )),
        Box::new(SetAttributeModifier::new(
            Attribute::VELOCITY,
            (randomized_velocity_direction * randomized_initial_speed).expr(),
        )),
    ];
    let mut update_modifiers: Vec<BoxedModifier> = Vec::new();
    let mut render_modifiers: Vec<Box<dyn RenderModifier>> = vec![
        Box::new(SetColorModifier::new(Vec4::from_array(
            legacy_nif_particle_effect.initial_color,
        ))),
        Box::new(SetSizeModifier {
            size: Vec3::splat(legacy_nif_particle_effect.initial_size).into(),
        }),
    ];

    for modifier in &legacy_nif_particle_effect.modifiers {
        match modifier {
            LegacyNifParticleModifier::Rotation {
                radians_per_second, ..
            } => {
                initialization_modifiers.push(Box::new(SetAttributeModifier::new(
                    Attribute::F32_0,
                    expression_writer.lit(*radians_per_second).expr(),
                )));
                render_modifiers.push(Box::new(
                    OrientModifier::new(OrientMode::ParallelCameraDepthPlane).with_rotation(
                        (expression_writer.attr(Attribute::F32_0)
                            * expression_writer.attr(Attribute::AGE))
                        .expr(),
                    ),
                ));
            }
            LegacyNifParticleModifier::ColorOverLifetime { keys, .. } => {
                let mut gradient = Gradient::new();
                keys.iter().for_each(|key| {
                    gradient.add_key(key.time, Vec4::from_array(key.value));
                });
                render_modifiers.push(Box::new(ColorOverLifetimeModifier::new(gradient)));
            }
            LegacyNifParticleModifier::GrowFade {
                grow_seconds,
                fade_seconds,
            } => {
                let mut gradient = Gradient::new();
                for (time, size) in legacy_particle_size_keys(
                    legacy_nif_particle_effect.initial_size,
                    legacy_nif_particle_effect.lifetime_seconds[1],
                    *grow_seconds,
                    *fade_seconds,
                ) {
                    gradient.add_key(time, Vec3::splat(size));
                }
                render_modifiers.push(Box::new(SizeOverLifetimeModifier {
                    gradient,
                    screen_space_size: false,
                }));
            }
            LegacyNifParticleModifier::DirectionalGravity {
                direction: gravity_direction,
                acceleration,
            } => update_modifiers.push(Box::new(AccelModifier::new(
                expression_writer
                    .lit(legacy_particle_vector(*gravity_direction).normalize_or_zero() * *acceleration)
                    .expr(),
            ))),
            LegacyNifParticleModifier::PointGravity {
                position,
                force,
                decay,
            } => update_modifiers.push(Box::new(PointGravityParticleUpdateModifier {
                gravity_position: legacy_particle_vector(*position),
                gravity_force: *force,
                distance_decay: *decay,
            })),
            LegacyNifParticleModifier::PlanarCollision {
                bounce,
                die_on_collide,
                plane_normal,
                plane_constant,
                ..
            } => update_modifiers.push(Box::new(PlaneCollisionParticleUpdateModifier {
                plane_normal: legacy_particle_vector(*plane_normal).normalize_or_zero(),
                plane_constant: *plane_constant,
                velocity_rebound: *bounce,
                kill_after_contact: *die_on_collide,
            })),
            LegacyNifParticleModifier::MeshSelection { .. } => {}
        }
    }

    let mut expression_module = expression_writer.finish();
    if legacy_nif_particle_effect.base_texture.is_some() && !legacy_nif_particle_effect.mesh_particles {
        expression_module.add_texture_slot_with_clamp_linear("legacy_particle_base", true);
        render_modifiers.push(Box::new(LegacyParticleTextureModifier));
    }
    let mut hanabi_effect_asset = HanabiEffectAsset::new(
        legacy_nif_particle_effect.capacity.max(1),
        SpawnerSettings::rate(legacy_nif_particle_effect.emit_rate.max(0.0).into()),
        expression_module,
    )
    .with_name(format!(
        "particle-block-{}",
        legacy_nif_particle_effect.source_block
    ));
    for modifier in initialization_modifiers {
        hanabi_effect_asset = hanabi_effect_asset.add_modifier(ModifierContext::Init, modifier);
    }
    for modifier in update_modifiers {
        hanabi_effect_asset = hanabi_effect_asset.add_modifier(ModifierContext::Update, modifier);
    }
    for modifier in render_modifiers {
        hanabi_effect_asset = hanabi_effect_asset.add_render_modifier(modifier);
    }
    hanabi_effect_asset
}


// Legacy particle documents retain raw NIF Z-up values. Their scene nodes
// already use the converted Y-up basis; local particle vectors must agree.
fn legacy_particle_vector(source: [f32; 3]) -> Vec3 {
    Vec3::from_array(crate::source_coordinate_conversion::convert_source_z_up_vector_to_bevy_y_up_coordinates(source))
}

fn legacy_particle_random_extents(source: [f32; 3]) -> Vec3 {
    // The random distribution is symmetric around zero, so only the axis
    // permutation and absolute extent are relevant.
    legacy_particle_vector(source).abs()
}

// Hanabi's size-over-lifetime gradient assigns absolute sizes, not
// multipliers. Preserve the authored size and avoid duplicate/reversed keys
// when grow/fade is zero or the two windows overlap. A normalized gradient
// uses the maximum authored lifetime, as the previous implementation did.
fn legacy_particle_size_keys(size: f32, lifetime: f32, grow: f32, fade: f32) -> Vec<(f32, f32)> {
    let size = if size.is_finite() { size.max(0.0) } else { 0.0 };
    let lifetime = if lifetime.is_finite() { lifetime.max(f32::EPSILON) } else { 1.0 };
    let fraction = |seconds: f32| if seconds.is_finite() {
        (seconds / lifetime).clamp(0.0, 1.0)
    } else { 0.0 };
    let grow = fraction(grow);
    let fade = fraction(fade);
    let mut times = vec![0.0, 1.0];
    if grow + fade > 1.0 {
        times.push(grow / (grow + fade));
    } else {
        times.extend([grow, 1.0 - fade]);
    }
    times.sort_by(f32::total_cmp);
    times.dedup();
    times.into_iter().map(|t| {
        let rising = if grow > 0.0 { (t / grow).min(1.0) } else { 1.0 };
        let falling = if fade > 0.0 { ((1.0 - t) / fade).min(1.0) } else { 1.0 };
        (t, size * rising.min(falling))
    }).collect()
}

#[cfg(test)]
mod classic_legacy_particle_basis_tests {
    use super::*;

    #[test]
    fn native_particle_gravity_and_collision_normals_match_the_scene_basis() {
        assert_eq!(legacy_particle_vector([0.0, 0.0, -1.0]), Vec3::NEG_Y);
        assert_eq!(legacy_particle_vector([0.0, 0.0, 1.0]), Vec3::Y);
        assert_eq!(legacy_particle_vector([0.0, 1.0, 0.0]), Vec3::NEG_Z);
        assert_eq!(legacy_particle_random_extents([1.0, 2.0, 3.0]), Vec3::new(1.0, 3.0, 2.0));
        let normal = [0.0, 0.0, 1.0];
        let point = [1.0, 2.0, 3.0];
        assert_eq!(legacy_particle_vector(normal).dot(legacy_particle_vector(point)), 3.0);
    }
}

#[cfg(test)]
mod classic_legacy_particle_size_tests {
    use super::*;

    #[test]
    fn size_envelope_preserves_scale_and_handles_zero_and_overlapping_windows() {
        assert_eq!(legacy_particle_size_keys(0.2, 4.0, 1.0, 1.0),
            vec![(0.0, 0.0), (0.25, 0.2), (0.75, 0.2), (1.0, 0.0)]);
        assert_eq!(legacy_particle_size_keys(0.2, 4.0, 0.0, 0.0),
            vec![(0.0, 0.2), (1.0, 0.2)]);
        assert_eq!(legacy_particle_size_keys(2.0, 1.0, 1.0, 1.0),
            vec![(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]);
    }
}


// Keep the legacy particle's authored color and alpha envelope, modulated
// by its external texture. Native blend/test modes are a separate feature.
#[derive(Reflect, Clone, Debug)]
struct LegacyParticleTextureModifier;

impl bevy_hanabi::prelude::Modifier for LegacyParticleTextureModifier {
    fn context(&self) -> ModifierContext { ModifierContext::Render }
    fn attributes(&self) -> std::borrow::Cow<'_, [Attribute]> {
        std::borrow::Cow::Borrowed(&[])
    }
    fn boxed_clone(&self) -> BoxedModifier { Box::new(self.clone()) }
    fn apply(&self, _: &mut bevy_hanabi::prelude::Module, _: &mut bevy_hanabi::prelude::ShaderWriter)
        -> Result<(), bevy_hanabi::prelude::ExprError> { Ok(()) }
    fn as_render(&self) -> Option<&dyn RenderModifier> { Some(self) }
    fn as_render_mut(&mut self) -> Option<&mut dyn RenderModifier> { Some(self) }
    fn into_boxed_render(self: Box<Self>) -> Option<Box<dyn RenderModifier>> { Some(self) }
}

impl RenderModifier for LegacyParticleTextureModifier {
    fn apply_render(&self, _: &mut bevy_hanabi::prelude::Module,
        context: &mut bevy_hanabi::prelude::RenderContext)
        -> Result<(), bevy_hanabi::prelude::ExprError>
    {
        context.set_needs_uv();
        context.fragment_code += r#"
color = color * textureSample(material_texture_0, material_sampler_0, uv);
if color.a <= 0.0 { discard; }
"#;
        Ok(())
    }
    fn boxed_render_clone(&self) -> Box<dyn RenderModifier> { Box::new(self.clone()) }
    fn as_modifier(&self) -> &dyn bevy_hanabi::prelude::Modifier { self }
}
