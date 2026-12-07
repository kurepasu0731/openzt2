use openzt2_game_assets::world_definitions::world_definition_asset_set_state_and_borrowing_queries::WorldDefinitionsView;
use openzt2_world_state::simulation_time::deterministic_random_stream::DeterministicRng;
use bevy::prelude::*;
use openzt2_zoo_state::locomotion::locomotion_types::SpatialGrid;
use openzt2_game_data::world_definitions::guest_simulation_definitions::GuestDefinition;
use openzt2_game_data::world_definitions::guest_simulation_definitions::GuestGenerationPolicy;
use openzt2_game_data::world_definitions::guest_simulation_definitions::GuestRarity;

pub(super) fn choose_guest_definition<'a>(
    definitions: WorldDefinitionsView<'a>,
    rarity: GuestRarityBucket,
    rng: &mut DeterministicRng,
) -> Option<&'a GuestDefinition> {
    [
        rarity,
        GuestRarityBucket::Common,
        GuestRarityBucket::Uncommon,
        GuestRarityBucket::Rare,
    ]
    .into_iter()
    .find_map(|rarity| {
        let matching = definitions
            .guest_definitions()
            .filter(|definition| guest_definition_matches_rarity(definition, rarity))
            .count();
        let selected = (matching != 0).then(|| rng.next_u32() as usize % matching)?;
        definitions
            .guest_definitions()
            .filter(|definition| guest_definition_matches_rarity(definition, rarity))
            .nth(selected)
    })
}

#[derive(Clone, Copy)]
pub(super) enum GuestRarityBucket {
    Common,
    Uncommon,
    Rare,
}

pub(super) fn choose_guest_rarity(
    thresholds: [u16; 2],
    rng: &mut DeterministicRng,
) -> GuestRarityBucket {
    let roll = (rng.next_u32() % 100) as u16;
    if roll < thresholds[0] {
        GuestRarityBucket::Rare
    } else if roll < thresholds[1] {
        GuestRarityBucket::Uncommon
    } else {
        GuestRarityBucket::Common
    }
}

fn guest_definition_matches_rarity(guest: &GuestDefinition, rarity: GuestRarityBucket) -> bool {
    matches!(
        (&guest.rarity, rarity),
        (GuestRarity::Common, GuestRarityBucket::Common)
            | (GuestRarity::Uncommon, GuestRarityBucket::Uncommon)
            | (GuestRarity::Rare, GuestRarityBucket::Rare)
    )
}

pub(super) fn generation_delay_ticks(
    asset: WorldDefinitionsView<'_>,
    policy: &GuestGenerationPolicy,
    rng: &mut DeterministicRng,
) -> u64 {
    let low = policy.delay_ns[0];
    let high = policy.delay_ns[1].max(low);
    let delay_ns = low.saturating_add(guest_generation_delay_offset_ns(
        high.saturating_sub(low),
        rng.next_u32(),
    ));
    let fixed_hz = u64::from(asset.timing().fixed_hz.max(1));
    delay_ns_to_ticks(delay_ns, fixed_hz)
}

fn delay_ns_to_ticks(delay_ns: u64, fixed_hz: u64) -> u64 {
    let ticks = (u128::from(delay_ns) * u128::from(fixed_hz))
        .div_ceil(1_000_000_000);
    u64::try_from(ticks).unwrap_or(u64::MAX)
}

pub(super) fn guest_spawn_probability(
    policy: &GuestGenerationPolicy,
    fame_half_stars: u8,
    admission_cents: i64,
    species_count: u32,
) -> f32 {
    let fame_multiplier = 1.0
        + f32::from(policy.fame_rate_increase_permille_per_half_star)
            * 0.001
            * f32::from(fame_half_stars);
    let normal = i64::from(policy.normal_admission_cents[0]).max(1);
    let price_percent = (admission_cents - normal) as f32 * 100.0 / normal as f32;
    let price_adjustment = policy
        .price_adjustments
        .iter()
        .find(|row| {
            let bounds = row.percent_range;
            price_percent >= bounds[0] && price_percent <= bounds[1]
        })
        .map(|row| row.percent_adjustment + row.percent_delta * price_percent)
        .unwrap_or(0.0);
    let species_step = u32::from(policy.species_adjustment.species_per_adjustment).max(1);
    let species_steps = species_count / species_step;
    let species_adjustment = (species_steps as f32
        * policy.species_adjustment.percent_per_adjustment)
        .min(policy.species_adjustment.maximum_percent_adjustment);
    (policy.base_spawn_probability * fame_multiplier + price_adjustment + species_adjustment)
        .max(policy.minimum_spawn_rate)
        .clamp(0.0, 1.0)
}

/// Where a guest appears: displaced from the entrance gate when guests spawn
/// at the entrance, otherwise at the authored world emitter. `None` while the
/// map's extent is not yet known.
pub(super) fn guest_arrival_position(
    policy: &GuestGenerationPolicy,
    entrance: Vec3,
    gate_rotation: Quat,
    grid: &SpatialGrid,
    rng: &mut DeterministicRng,
) -> Option<Vec3> {
    let base = if policy.spawn_at_entrance {
        displaced_from_entrance_gate(entrance, gate_rotation, policy.arrival_offset_m, grid)?
    } else {
        // Source ground (x, y) is Bevy (x, -z).
        Vec3::new(
            policy.default_emitter_m[0],
            entrance.y,
            -policy.default_emitter_m[1],
        )
    };
    let position = if !policy.stagger || policy.stagger_square_m <= 0.0 {
        base
    } else {
        let width = policy.stagger_square_m;
        base + Vec3::new(
            (random_unit(rng) - 0.5) * width,
            0.0,
            (random_unit(rng) - 0.5) * width,
        )
    };
    // A stagger or a fixed emitter can leave the navigable map even when
    // the gate displacement itself was clipped.
    clamp_guest_position_to_navigation_grid(position, grid)
}

/// Applies an authored guest-manager displacement, in metres along the gate's
/// own source x and y axes, to the entrance anchor.
///
/// The authored arrival displacement (100 m out from the gate) can leave the
/// map, where nothing can walk. The original's world extends past the playable
/// map; ours ends at the navigation grid, so the point is pulled back along the
/// displacement to the last point inside the grid, half a cell in from its
/// edge so it lies within a cell. Guests still appear outside the gate and walk
/// in. `None` while the grid is not yet built.
pub(super) fn displaced_from_entrance_gate(
    entrance: Vec3,
    gate_rotation: Quat,
    offset_m: [f32; 2],
    grid: &SpatialGrid,
) -> Option<Vec3> {
    let (minimum, maximum) = guest_navigation_bounds(grid)?;
    // Source ground (x, y) is Bevy (x, -z) in the gate's local frame.
    let displacement = gate_rotation * Vec3::new(offset_m[0], 0.0, -offset_m[1]);
    let start = entrance.xz();
    let delta = displacement.xz();
    // Largest fraction of the displacement that stays inside the inset grid.
    let mut reach = 1.0_f32;
    for axis in 0..2 {
        if delta[axis] > 0.0 {
            reach = reach.min((maximum[axis] - start[axis]) / delta[axis]);
        } else if delta[axis] < 0.0 {
            reach = reach.min((minimum[axis] - start[axis]) / delta[axis]);
        }
    }
    clamp_guest_position_to_navigation_grid(entrance + displacement * reach.clamp(0.0, 1.0), grid)
}

fn guest_navigation_bounds(grid: &SpatialGrid) -> Option<(Vec2, Vec2)> {
    if grid.width == 0 || grid.height == 0
        || !grid.cell_size_m.is_finite() || grid.cell_size_m <= 0.0
        || !grid.origin.is_finite()
    {
        return None;
    }
    let inset = grid.cell_size_m * 0.5;
    let minimum = grid.origin + Vec2::splat(inset);
    let maximum = grid.origin + Vec2::new(grid.width as f32, grid.height as f32) * grid.cell_size_m
        - Vec2::splat(inset);
    (minimum.is_finite() && maximum.is_finite()
        && minimum.x <= maximum.x && minimum.y <= maximum.y).then_some((minimum, maximum))
}

fn clamp_guest_position_to_navigation_grid(position: Vec3, grid: &SpatialGrid) -> Option<Vec3> {
    let (minimum, maximum) = guest_navigation_bounds(grid)?;
    if !position.is_finite() {
        return None;
    }
    let ground = position.xz().clamp(minimum, maximum);
    Some(Vec3::new(ground.x, position.y, ground.y))
}

pub(super) fn random_unit(rng: &mut DeterministicRng) -> f32 {
    rng.next_u32() as f32 / u32::MAX as f32
}


/// Preserve the existing single random draw and the legacy mapping for short
/// intervals. A nanosecond span wider than u32 must scale that draw instead:
/// a modulo of a 32-bit value can never reach its upper portion.
fn guest_generation_delay_offset_ns(span: u64, draw: u32) -> u64 {
    if span < u64::from(u32::MAX) {
        return u64::from(draw) % (span + 1);
    }
    ((u128::from(draw) * (u128::from(span) + 1)) >> 32) as u64
}

#[cfg(test)]
mod delay_tests {
    use super::*;

    #[test]
    fn wide_delay_spans_reach_the_authored_upper_region() {
        let span = 8_000_000_000;
        assert_eq!(guest_generation_delay_offset_ns(span, 0), 0);
        assert_eq!(guest_generation_delay_offset_ns(span, 1 << 31), 4_000_000_000);
        let upper = guest_generation_delay_offset_ns(span, u32::MAX);
        assert!(upper > 7_999_999_990 && upper <= span);
        assert_eq!(guest_generation_delay_offset_ns(u64::from(u32::MAX), u32::MAX), u64::from(u32::MAX));
        assert!(guest_generation_delay_offset_ns(u64::MAX, u32::MAX) > u64::MAX / 2);
    }

    #[test]
    fn long_delay_conversion_does_not_saturate_before_division() {
        assert_eq!(delay_ns_to_ticks(1, 20), 1);
        assert_eq!(delay_ns_to_ticks(1_000_000_000, 20), 20);
        assert_eq!(delay_ns_to_ticks(1_000_000_001, 20), 21);
        assert_eq!(delay_ns_to_ticks(u64::MAX, 60), 1_106_804_644_423);
        assert_eq!(delay_ns_to_ticks(u64::MAX, u64::MAX), u64::MAX);
    }

    #[test]
    fn short_spans_preserve_the_existing_mapping() {
        for draw in [0, 1, 123, u32::MAX] {
            assert_eq!(guest_generation_delay_offset_ns(0, draw), 0);
            assert_eq!(guest_generation_delay_offset_ns(999, draw), u64::from(draw) % 1000);
        }
    }
}


#[cfg(test)]
mod guest_arrival_grid_tests {
    use super::*;

    #[test]
    fn positions_after_stagger_or_fixed_emitter_stay_inside_navigation_grid() {
        let grid = SpatialGrid {
            origin: Vec2::new(0.0, -50.0),
            cell_size_m: 2.0,
            width: 50,
            height: 25,
            ..Default::default()
        };
        assert_eq!(
            clamp_guest_position_to_navigation_grid(Vec3::new(-20.0, 3.0, 12.0), &grid),
            Some(Vec3::new(1.0, 3.0, -1.0)),
        );
        assert_eq!(
            clamp_guest_position_to_navigation_grid(Vec3::new(40.0, 3.0, -12.0), &grid),
            Some(Vec3::new(40.0, 3.0, -12.0)),
        );
        assert_eq!(
            displaced_from_entrance_gate(Vec3::new(40.0, 3.0, 5.0), Quat::IDENTITY, [0.0, -10.0], &grid),
            Some(Vec3::new(40.0, 3.0, -1.0)),
        );
    }

    #[test]
    fn invalid_navigation_bounds_and_nonfinite_positions_are_rejected() {
        let mut grid = SpatialGrid {
            origin: Vec2::ZERO, cell_size_m: 2.0, width: 1, height: 1,
            ..Default::default()
        };
        assert_eq!(
            clamp_guest_position_to_navigation_grid(Vec3::ZERO, &grid),
            Some(Vec3::new(1.0, 0.0, 1.0)),
        );
        assert!(clamp_guest_position_to_navigation_grid(Vec3::splat(f32::NAN), &grid).is_none());
        grid.cell_size_m = 0.0;
        assert!(clamp_guest_position_to_navigation_grid(Vec3::ZERO, &grid).is_none());
    }
}

#[cfg(test)]
mod classic_guest_spawn_probability_tests {
    use super::*;
    use openzt2_game_data::world_definitions::guest_simulation_definitions::{
        GuestNeedSurveyPolicy, GuestNeedSurveySignals, GuestPriceAdjustment, GuestSpeciesAdjustment,
    };

    #[test]
    fn zero_base_probability_preserves_classic_minimum_arrival_rate() {
        // Synthetic policy with the measured base-game probability and delay values.
        let policy = GuestGenerationPolicy {
            enabled: true,
            use_test_type: false,
            maximum_guests_base: 30,
            maximum_guests_per_half_star: 10,
            spawn_at_entrance: true,
            arrival_offset_m: [0.0, -100.0],
            departure_offset_m: [-2.0, -100.0],
            delay_ns: [1_000_000_000, 6_000_000_000],
            default_emitter_m: [100.0, 100.0],
            stagger: false,
            stagger_square_m: 10.0,
            base_spawn_probability: 0.0,
            minimum_spawn_rate: 0.15,
            normal_admission_cents: [2400, 1200],
            fame_rate_increase_permille_per_half_star: 50,
            rarity_thresholds: [0, 0],
            price_adjustments: vec![GuestPriceAdjustment {
                percent_range: [0.0, 100.0],
                percent_delta: 0.0,
                percent_adjustment: 0.0,
            }],
            species_adjustment: GuestSpeciesAdjustment {
                species_per_adjustment: 0,
                percent_per_adjustment: 0.0,
                maximum_percent_adjustment: 0.0,
            },
            need_survey: GuestNeedSurveyPolicy {
                check_interval_ns: 5_000_000_000,
                maximum_critical_hits_per_month: 5.0,
                maximum_education_points_per_view: 10.0,
                maximum_entertainment_points_per_view: 20.0,
                monitored: GuestNeedSurveySignals::EMPTY,
            },
        };
        for half_stars in [0, 1, 10] {
            assert_eq!(guest_spawn_probability(&policy, half_stars, 2400, 1), 0.15);
        }
    }
}
