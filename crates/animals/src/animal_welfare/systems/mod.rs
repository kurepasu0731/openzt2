use bevy::prelude::*;
use openzt2_game_data::species::{NeedKind, SpeciesNeed};

use openzt2_game_assets::species::species_asset_types::{SpeciesAsset, SpeciesAssets};
use openzt2_world_state::simulation_time::deterministic_random_stream::DeterministicRng;
use openzt2_world_state::simulation_time::deterministic_random_stream::RngDomain;
use openzt2_world_state::simulation_time::deterministic_random_stream::ZooSeed;
use openzt2_world_state::world_spawn::persistent_id_types::PersistentId;
use openzt2_zoo_state::animal_health::types::Dead;
use openzt2_zoo_state::animal_lifecycle::types::Animal;
use openzt2_zoo_state::animal_lifecycle::types::SpeciesHandle;

use super::{
    calculations::{
        animal_need_crossed_authored_threshold, calculate_mean_animal_welfare_with_habitat_limit,
        clamp_animal_need_q16_after_delta, classify_animal_welfare_against_authored_thresholds,
        convert_animal_need_q16_to_permille,
    },
    types::*,
};

fn need_rank(kind: &NeedKind) -> Option<usize> {
    Some(match kind {
        NeedKind::Hunger => 0,
        NeedKind::Thirst => 1,
        NeedKind::Rest => 2,
        NeedKind::Privacy => 3,
        NeedKind::Social => 4,
        NeedKind::Exercise => 5,
        NeedKind::Stimulation => 6,
        NeedKind::Environment => 7,
        NeedKind::Health => 8,
        NeedKind::Hygiene => 9,
        NeedKind::Bathroom => 10,
        NeedKind::Reproduction => return None,
    })
}

fn sample_initial_need(random: &mut DeterministicRng, need: &SpeciesNeed) -> i32 {
    let minimum = need.initial_wellness_permille_range[0].min(1000);
    let maximum = need.initial_wellness_permille_range[1].min(1000).max(minimum);
    let width = u32::from(maximum - minimum) + 1;
    let sampled = minimum + random.range_u32(width).unwrap_or_default() as u16;
    i32::from(sampled) * Q16_ONE
}

fn species_reproduction_need<'a>(
    index: &'a SpeciesAssets,
    assets: &'a Assets<SpeciesAsset>,
    handle: &SpeciesHandle,
) -> Option<&'a SpeciesNeed> {
    index
        .get(assets)?
        .find(handle.species)?
        .needs
        .iter()
        .find(|need| need.kind == NeedKind::Reproduction)
}

fn species_needs<'a>(
    index: &'a SpeciesAssets,
    assets: &'a Assets<SpeciesAsset>,
    handle: &SpeciesHandle,
) -> Option<[&'a SpeciesNeed; 11]> {
    let species = index.get(assets)?.find(handle.species)?;
    let rows = &species.needs;
    let mut found: [Option<&SpeciesNeed>; 11] = [None; 11];
    for row in rows {
        if let Some(rank) = need_rank(&row.kind) {
            found[rank] = Some(row);
        }
    }
    Some([
        found[0]?, found[1]?, found[2]?, found[3]?, found[4]?, found[5]?, found[6]?, found[7]?,
        found[8]?, found[9]?, found[10]?,
    ])
}

/// Identify absent welfare rows without inventing default biological values.
fn missing_welfare_need_kinds<'a>(kinds: impl IntoIterator<Item = &'a NeedKind>) -> Vec<NeedKind> {
    let mut present = [false; 11];
    for kind in kinds {
        if let Some(rank) = need_rank(kind) {
            present[rank] = true;
        }
    }
    [
        NeedKind::Hunger, NeedKind::Thirst, NeedKind::Rest, NeedKind::Privacy,
        NeedKind::Social, NeedKind::Exercise, NeedKind::Stimulation,
        NeedKind::Environment, NeedKind::Health, NeedKind::Hygiene, NeedKind::Bathroom,
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(rank, kind)| (!present[rank]).then_some(kind))
    .collect()
}

pub(crate) fn initialize_animal_needs(
    mut commands: Commands,
    zoo_seed: Res<ZooSeed>,
    assets: Res<Assets<SpeciesAsset>>,
    index: Res<SpeciesAssets>,
    mut reported_incomplete_species: Local<std::collections::HashSet<openzt2_game_data::AssetId>>,
    animals: Query<
        (
            Entity,
            &PersistentId,
            &SpeciesHandle,
            Option<
                &crate::animal_lifecycle::scripted_animal_spawning::ScriptedAnimalInitialization,
            >,
        ),
        (With<Animal>, Without<AnimalWelfare>, Without<Dead>),
    >,
) {
    for (entity, persistent_id, species, scripted) in &animals {
        let Some(needs) = species_needs(&index, &assets, species) else {
            // Only report a loaded species, not an asset still being hydrated.
            if let Some(definition) = index.get(&assets).and_then(|view| view.find(species.species)) {
                if reported_incomplete_species.insert(species.species) {
                    let missing = missing_welfare_need_kinds(definition.needs.iter().map(|row| &row.kind));
                    warn!(species = ?species.species, ?missing, "animal welfare initialization blocked by missing authored needs");
                }
            }
            continue;
        };
        reported_incomplete_species.remove(&species.species);
        let mut random =
            DeterministicRng::from_entity(*zoo_seed, *persistent_id, RngDomain::AnimalNeeds);
        let mut sample = |need: &SpeciesNeed| sample_initial_need(&mut random, need);
        let mut initial = needs.map(&mut sample);
        // Sampled after the welfare needs so their streams stay as they were.
        let reproduction_row = species_reproduction_need(&index, &assets, species);
        let mut reproduction = reproduction_row.map(&mut sample);
        if let Some(scripted) = scripted {
            for (kind, value) in &scripted.needs {
                let value = (*value).clamp(0, MAX_NEED_Q16);
                match need_rank(kind) {
                    Some(rank) => initial[rank] = value,
                    None => reproduction = reproduction.map(|_| value),
                }
            }
        }
        // The next assessment uses live membership and species population.
        let suitability = HabitatSuitability::default();
        let value = calculate_mean_animal_welfare_with_habitat_limit(
            std::array::from_fn(|index| initial[index]),
            suitability,
        );
        let critical = needs
            .iter()
            .take(10)
            .map(|need| need.critical_wellness_threshold.unwrap_or(0))
            .sum::<u16>()
            / 10;
        let good = needs
            .iter()
            .take(10)
            .map(|need| need.cessation_wellness_threshold.unwrap_or(1000))
            .sum::<u16>()
            / 10;
        let mut trigger_state = NeedTriggerState::default();
        for (index, need) in needs.iter().enumerate() {
            trigger_state.observe(
                index,
                initial[index],
                need.trigger_wellness_threshold,
                need.cessation_wellness_threshold,
            );
        }
        if let (Some(row), Some(value)) = (reproduction_row, reproduction) {
            trigger_state.observe(
                REPRODUCTION_TRIGGER_INDEX,
                value,
                row.trigger_wellness_threshold,
                row.cessation_wellness_threshold,
            );
            commands.entity(entity).insert(ReproductionNeed(value));
        }
        commands.entity(entity).insert((
            Hunger(initial[0]),
            Thirst(initial[1]),
            RestNeed(initial[2]),
            PrivacyNeed(initial[3]),
            SocialNeed(initial[4]),
            ExerciseNeed(initial[5]),
            StimulationNeed(initial[6]),
            EnvironmentNeed(initial[7]),
            HealthNeed(initial[8]),
        ));
        commands.entity(entity).insert((
            HygieneNeed(initial[9]),
            BathroomNeed(initial[10]),
            trigger_state,
            suitability,
            AnimalWelfare(value),
            CumulativeNeedPoints::default(),
            NeedPoints::default(),
            classify_animal_welfare_against_authored_thresholds(value, critical, good),
        ));
        if scripted.is_some() {
            commands.entity(entity).remove::<crate::animal_lifecycle::scripted_animal_spawning::ScriptedAnimalInitialization>();
        }
    }
}

// `animal.xml`'s `f_NeedPointUpdateInterval`, `f_NeedPointGoodDelta`,
// `f_NeedPointBadDelta` and `f_NeedPointMax`; read them from the animal
// family if a species ever authors its own.
const NEED_POINT_UPDATE_SECONDS: f32 = 3.0;
const NEED_POINT_DELTA: f32 = 0.2;
const NEED_POINT_MAX: f32 = 100.0;

/// One need-point update: the branch matching the animal's needs grows and
/// the other shrinks by the same delta, so a moment of a met need doesn't wipe
/// out a long spell of unhappiness.
pub(super) fn step_need_points(points: &mut NeedPoints, unmet: bool) {
    let (grows, shrinks) = if unmet {
        (&mut points.bad, &mut points.good)
    } else {
        (&mut points.good, &mut points.bad)
    };
    *grows = (*grows + NEED_POINT_DELTA).min(NEED_POINT_MAX);
    *shrinks = (*shrinks - NEED_POINT_DELTA).max(0.0);
}

/// Every update an animal with an unmet need gains bad need points and loses
/// good ones, and an animal whose needs are all met the other way round.
pub(super) fn update_need_points(
    time: Res<Time<Fixed>>,
    mut animals: Query<(Entity, &NeedTriggerState, &mut NeedPoints), (With<Animal>, Without<Dead>)>,
    mut outcomes: MessageWriter<AccumulateNeedPoints>,
) {
    for (animal, triggers, mut points) in &mut animals {
        points.seconds_until_update -= time.delta_secs();
        if points.seconds_until_update > 0.0 {
            continue;
        }
        points.seconds_until_update += NEED_POINT_UPDATE_SECONDS;
        let unmet = triggers.0 != 0;
        step_need_points(&mut points, unmet);
        outcomes.write(AccumulateNeedPoints {
            animal,
            good: if unmet { 0.0 } else { NEED_POINT_DELTA },
            bad: if unmet { NEED_POINT_DELTA } else { 0.0 },
        });
    }
}

/// Add need-point outcomes to the lifetime counters without clamping them.
pub(super) fn accumulate_need_points(
    mut outcomes: MessageReader<AccumulateNeedPoints>,
    mut animals: Query<&mut CumulativeNeedPoints, (With<Animal>, Without<Dead>)>,
) {
    for outcome in outcomes.read() {
        let Ok(mut cumulative) = animals.get_mut(outcome.animal) else {
            continue;
        };
        cumulative.good += outcome.good;
        cumulative.bad += outcome.bad;
    }
}

fn rate_result(value: i32, row: &SpeciesNeed) -> (i32, bool) {
    let next = clamp_animal_need_q16_after_delta(value, row.wellness_adjustment_per_update_q16);
    let crossed = animal_need_crossed_authored_threshold(
        value,
        next,
        row.trigger_wellness_threshold,
        row.cessation_wellness_threshold,
    );
    (next, crossed)
}

#[allow(clippy::type_complexity)]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource guards by value"
)]
pub(super) fn decay_animal_needs(
    mut commands: Commands,
    time: Res<Time<Fixed>>,
    seed: Res<ZooSeed>,
    (definitions, definition_assets): (
        Res<openzt2_game_assets::world_definitions::world_definition_asset_set_state_and_borrowing_queries::WorldDefinitions>,
        Res<Assets<openzt2_game_assets::world_definitions::world_definition_document_asset_and_demand_loaded_dependency_paths::WorldDefinitionAsset>>,
    ),
    (assets, index): (Res<Assets<SpeciesAsset>>, Res<SpeciesAssets>),
    mut animals: Query<
        (
            Entity,
            &PersistentId,
            &SpeciesHandle,
            (
                &mut Hunger,
                &mut Thirst,
                &mut RestNeed,
                &mut PrivacyNeed,
                &mut SocialNeed,
                &mut ExerciseNeed,
                &mut StimulationNeed,
                &mut EnvironmentNeed,
                &mut HealthNeed,
                &mut HygieneNeed,
                &mut BathroomNeed,
            ),
            &mut NeedTriggerState,
            Option<&mut AnimalNeedAdjustmentTimer>,
            Option<&mut ReproductionNeed>,
        ),
        (With<Animal>, Without<Dead>),
    >,
    mut changed: MessageWriter<NeedChanged>,
) {
    let Some(definitions) = definitions.get(&definition_assets) else {
        return;
    };
    let Some(policy) = definitions.need_adjustment() else {
        return;
    };
    if !policy.enabled {
        return;
    }
    let step_ns = u64::try_from(time.timestep().as_nanos()).unwrap_or(u64::MAX);
    for (
        entity,
        persistent_id,
        species,
        (
            mut hunger,
            mut thirst,
            mut rest,
            mut privacy,
            mut social,
            mut exercise,
            mut stimulation,
            mut environment,
            mut health,
            mut hygiene,
            mut bathroom,
        ),
        mut triggers,
        timer,
        reproduction,
    ) in &mut animals
    {
        let Some(needs) = species_needs(&index, &assets, species) else {
            continue;
        };
        let mut state = timer
            .as_deref()
            .copied()
            .unwrap_or_else(|| AnimalNeedAdjustmentTimer {
                remaining_ns: 0,
                random: DeterministicRng::from_entity(
                    *seed,
                    *persistent_id,
                    RngDomain::AnimalNeeds,
                ),
            });
        let due = openzt2_zoo_state::need_adjustment::advance_need_adjustment_timer(
            &mut state.remaining_ns,
            step_ns,
            policy.delay_steps,
            &mut state.random,
        );
        if let Some(mut timer) = timer {
            *timer = state;
        } else {
            commands.entity(entity).insert(state);
        }
        if !due {
            continue;
        }
        let values = [
            &mut hunger.0,
            &mut thirst.0,
            &mut rest.0,
            &mut privacy.0,
            &mut social.0,
            &mut exercise.0,
            &mut stimulation.0,
            &mut environment.0,
            &mut health.0,
            &mut hygiene.0,
            &mut bathroom.0,
        ];
        for (index, (value, need)) in values.into_iter().zip(needs).enumerate() {
            let (next, crossed) = rate_result(*value, need);
            *value = next;
            triggers.observe(
                index,
                next,
                need.trigger_wellness_threshold,
                need.cessation_wellness_threshold,
            );
            if crossed {
                changed.write(NeedChanged {
                    animal: entity,
                    need: need.kind,
                    value: convert_animal_need_q16_to_permille(next),
                });
            }
        }
        if let (Some(mut reproduction), Some(need)) = (
            reproduction,
            species_reproduction_need(&index, &assets, species),
        ) {
            let (next, crossed) = rate_result(reproduction.0, need);
            reproduction.0 = next;
            triggers.observe(
                REPRODUCTION_TRIGGER_INDEX,
                next,
                need.trigger_wellness_threshold,
                need.cessation_wellness_threshold,
            );
            if crossed {
                changed.write(NeedChanged {
                    animal: entity,
                    need: need.kind,
                    value: convert_animal_need_q16_to_permille(next),
                });
            }
        }
    }
}

/// Animals from saves made before the reproduction need start it from its
/// authored initial range.
pub(crate) fn initialize_missing_reproduction_needs(
    mut commands: Commands,
    zoo_seed: Res<ZooSeed>,
    assets: Res<Assets<SpeciesAsset>>,
    index: Res<SpeciesAssets>,
    mut animals: Query<
        (Entity, &PersistentId, &SpeciesHandle, &mut NeedTriggerState),
        (
            With<Animal>,
            With<AnimalWelfare>,
            Without<ReproductionNeed>,
            Without<Dead>,
        ),
    >,
) {
    for (entity, persistent_id, species, mut triggers) in &mut animals {
        let (Some(need), Some(needs)) = (
            species_reproduction_need(&index, &assets, species),
            species_needs(&index, &assets, species),
        ) else {
            continue;
        };
        let mut random =
            DeterministicRng::from_entity(*zoo_seed, *persistent_id, RngDomain::AnimalNeeds);
        // Match the initial spawn's draw order, including variable-width
        // rejection sampling. Do not change the saved welfare values.
        for welfare in needs {
            let _ = sample_initial_need(&mut random, welfare);
        }
        let value = sample_initial_need(&mut random, need);
        // The absent component cannot have a meaningful previous trigger.
        triggers.0 &= !(1_u16 << REPRODUCTION_TRIGGER_INDEX);
        triggers.observe(REPRODUCTION_TRIGGER_INDEX, value,
            need.trigger_wellness_threshold, need.cessation_wellness_threshold);
        commands.entity(entity).insert(ReproductionNeed(value));
    }
}

/// `AdjustReproduction`, as the welfare needs' adjustment systems apply theirs.
pub(super) fn adjust_reproduction(
    mut messages: MessageReader<AdjustReproduction>,
    assets: Res<Assets<SpeciesAsset>>,
    index: Res<SpeciesAssets>,
    mut animals: Query<
        (&SpeciesHandle, &mut ReproductionNeed, &mut NeedTriggerState),
        (With<Animal>, Without<Dead>),
    >,
    mut changed: MessageWriter<NeedChanged>,
) {
    for message in messages.read() {
        let Ok((species, mut value, mut triggers)) = animals.get_mut(message.animal) else {
            continue;
        };
        let Some(need) = species_reproduction_need(&index, &assets, species) else {
            continue;
        };
        let old = value.0;
        let next = clamp_animal_need_q16_after_delta(old, message.delta_q16);
        value.0 = next;
        triggers.observe(
            REPRODUCTION_TRIGGER_INDEX,
            next,
            need.trigger_wellness_threshold,
            need.cessation_wellness_threshold,
        );
        if animal_need_crossed_authored_threshold(
            old,
            next,
            need.trigger_wellness_threshold,
            need.cessation_wellness_threshold,
        ) {
            changed.write(NeedChanged {
                animal: message.animal,
                need: NeedKind::Reproduction,
                value: convert_animal_need_q16_to_permille(next),
            });
        }
    }
}

macro_rules! adjustment_system {
    ($function:ident, $message:ty, $component:ty, $index:expr, $kind:expr) => {
        pub(super) fn $function(
            mut messages: MessageReader<$message>,
            assets: Res<Assets<SpeciesAsset>>,
            index: Res<SpeciesAssets>,
            mut animals: Query<
                (&SpeciesHandle, &mut $component, &mut NeedTriggerState),
                (With<Animal>, Without<Dead>),
            >,
            mut changed: MessageWriter<NeedChanged>,
        ) {
            for message in messages.read() {
                let Ok((species, mut value, mut triggers)) = animals.get_mut(message.animal) else {
                    continue;
                };
                let Some(needs) = species_needs(&index, &assets, species) else {
                    continue;
                };
                let old = value.0;
                let next = clamp_animal_need_q16_after_delta(old, message.delta_q16);
                if next != old {
                    value.0 = next;
                }
                triggers.observe(
                    $index,
                    next,
                    needs[$index].trigger_wellness_threshold,
                    needs[$index].cessation_wellness_threshold,
                );
                if animal_need_crossed_authored_threshold(
                    old,
                    next,
                    needs[$index].trigger_wellness_threshold,
                    needs[$index].cessation_wellness_threshold,
                ) {
                    changed.write(NeedChanged {
                        animal: message.animal,
                        need: $kind,
                        value: convert_animal_need_q16_to_permille(next),
                    });
                }
            }
        }
    };
}

adjustment_system!(adjust_hunger, AdjustHunger, Hunger, 0, NeedKind::Hunger);
adjustment_system!(adjust_thirst, AdjustThirst, Thirst, 1, NeedKind::Thirst);
adjustment_system!(adjust_rest, AdjustRest, RestNeed, 2, NeedKind::Rest);
adjustment_system!(
    adjust_privacy,
    AdjustPrivacy,
    PrivacyNeed,
    3,
    NeedKind::Privacy
);
adjustment_system!(adjust_social, AdjustSocial, SocialNeed, 4, NeedKind::Social);
adjustment_system!(
    adjust_exercise,
    AdjustExercise,
    ExerciseNeed,
    5,
    NeedKind::Exercise
);
adjustment_system!(
    adjust_stimulation,
    AdjustStimulation,
    StimulationNeed,
    6,
    NeedKind::Stimulation
);
adjustment_system!(
    adjust_environment,
    AdjustEnvironment,
    EnvironmentNeed,
    7,
    NeedKind::Environment
);
adjustment_system!(
    adjust_health_need,
    AdjustHealthNeed,
    HealthNeed,
    8,
    NeedKind::Health
);

adjustment_system!(
    adjust_hygiene,
    AdjustHygiene,
    HygieneNeed,
    9,
    NeedKind::Hygiene
);

adjustment_system!(
    adjust_bathroom,
    AdjustBathroom,
    BathroomNeed,
    10,
    NeedKind::Bathroom
);

fn apply_absolute_need(
    value: &mut i32,
    triggers: &mut NeedTriggerState,
    rank: usize,
    need: &SpeciesNeed,
    requested: i32,
) -> Option<u16> {
    let old = *value;
    let next = requested.clamp(0, MAX_NEED_Q16);
    *value = next;
    triggers.observe(rank, next, need.trigger_wellness_threshold, need.cessation_wellness_threshold);
    animal_need_crossed_authored_threshold(old, next,
        need.trigger_wellness_threshold, need.cessation_wellness_threshold)
        .then(|| convert_animal_need_q16_to_permille(next))
}

pub(super) fn set_animal_need(
    mut messages: MessageReader<SetAnimalNeed>,
    assets: Res<Assets<SpeciesAsset>>,
    index: Res<SpeciesAssets>,
    mut animals: Query<
        (
            &SpeciesHandle,
            &mut Hunger,
            &mut Thirst,
            &mut RestNeed,
            &mut PrivacyNeed,
            &mut SocialNeed,
            &mut ExerciseNeed,
            &mut StimulationNeed,
            &mut EnvironmentNeed,
            &mut HealthNeed,
            &mut HygieneNeed,
            &mut BathroomNeed,
            &mut NeedTriggerState,
            Option<&mut ReproductionNeed>,
        ),
        (With<Animal>, Without<Dead>),
    >,
    mut changed: MessageWriter<NeedChanged>,
) {
    for message in messages.read() {
        let Ok((
            species,
            mut hunger,
            mut thirst,
            mut rest,
            mut privacy,
            mut social,
            mut exercise,
            mut stimulation,
            mut environment,
            mut health,
            mut hygiene,
            mut bathroom,
            mut triggers,
            reproduction,
        )) = animals.get_mut(message.animal)
        else {
            continue;
        };
        // Apply absolute reproduction writes immediately, just like other
        // needs. Queuing deltas against the old value made successive Set
        // messages accumulate rather than letting the last value win.
        if message.need == NeedKind::Reproduction {
            let (Some(mut value), Some(need)) = (
                reproduction, species_reproduction_need(&index, &assets, species),
            ) else {
                continue;
            };
            if let Some(value) = apply_absolute_need(
                &mut value.0, &mut triggers, REPRODUCTION_TRIGGER_INDEX, need, message.value_q16,
            ) {
                changed.write(NeedChanged { animal: message.animal,
                    need: NeedKind::Reproduction, value });
            }
            continue;
        }
        let Some(needs) = species_needs(&index, &assets, species) else {
            continue;
        };
        let (index, value) = match message.need {
            NeedKind::Hunger => (0, &mut hunger.0),
            NeedKind::Thirst => (1, &mut thirst.0),
            NeedKind::Rest => (2, &mut rest.0),
            NeedKind::Privacy => (3, &mut privacy.0),
            NeedKind::Social => (4, &mut social.0),
            NeedKind::Exercise => (5, &mut exercise.0),
            NeedKind::Stimulation => (6, &mut stimulation.0),
            NeedKind::Environment => (7, &mut environment.0),
            NeedKind::Health => (8, &mut health.0),
            NeedKind::Hygiene => (9, &mut hygiene.0),
            NeedKind::Bathroom => (10, &mut bathroom.0),
            NeedKind::Reproduction => unreachable!("handled above"),
        };
        if let Some(value) = apply_absolute_need(
            value, &mut triggers, index, needs[index], message.value_q16,
        ) {
            changed.write(NeedChanged {
                animal: message.animal,
                need: message.need,
                value,
            });
        }
    }
}

pub(super) fn derive_animal_welfare(
    assets: Res<Assets<SpeciesAsset>>,
    index: Res<SpeciesAssets>,
    needs: Query<
        (
            Entity,
            &Hunger,
            &Thirst,
            &RestNeed,
            &PrivacyNeed,
            &SocialNeed,
            &ExerciseNeed,
            &StimulationNeed,
            &EnvironmentNeed,
            &HealthNeed,
            &HygieneNeed,
            &HabitatSuitability,
        ),
        Or<(
            Changed<Hunger>,
            Changed<Thirst>,
            Changed<RestNeed>,
            Changed<PrivacyNeed>,
            Changed<SocialNeed>,
            Changed<ExerciseNeed>,
            Changed<StimulationNeed>,
            Changed<EnvironmentNeed>,
            Changed<HealthNeed>,
            Changed<HygieneNeed>,
            Changed<HabitatSuitability>,
        )>,
    >,
    mut animals: Query<
        (&SpeciesHandle, &mut AnimalWelfare, &mut WelfareBand),
        (With<Animal>, Without<Dead>),
    >,
    mut changed: MessageWriter<WelfareChanged>,
) {
    for (
        entity,
        hunger,
        thirst,
        rest,
        privacy,
        social,
        exercise,
        stimulation,
        environment,
        health,
        hygiene,
        habitat,
    ) in &needs
    {
        let Ok((species, mut welfare, mut band)) = animals.get_mut(entity) else {
            continue;
        };
        let values = [
            hunger.0,
            thirst.0,
            rest.0,
            privacy.0,
            social.0,
            exercise.0,
            stimulation.0,
            environment.0,
            health.0,
            hygiene.0,
        ];
        let next_value = calculate_mean_animal_welfare_with_habitat_limit(values, *habitat);
        if welfare.0 != next_value {
            welfare.0 = next_value;
        }
        let Some(needs) = species_needs(&index, &assets, species) else {
            continue;
        };
        let critical = needs
            .iter()
            .take(10)
            .map(|need| need.critical_wellness_threshold.unwrap_or(0))
            .sum::<u16>()
            / 10;
        let good = needs
            .iter()
            .take(10)
            .map(|need| need.cessation_wellness_threshold.unwrap_or(1000))
            .sum::<u16>()
            / 10;
        let next_band =
            classify_animal_welfare_against_authored_thresholds(next_value, critical, good);
        if *band != next_band {
            changed.write(WelfareChanged {
                animal: entity,
                old: *band,
                new: next_band,
            });
            *band = next_band;
        }
    }
}


#[cfg(test)]
mod incomplete_welfare_diagnostic_tests {
    use super::*;

    #[test]
    fn missing_welfare_diagnostic_ignores_optional_reproduction() {
        let kinds = [
            NeedKind::Hunger, NeedKind::Thirst, NeedKind::Rest, NeedKind::Privacy,
            NeedKind::Social, NeedKind::Exercise, NeedKind::Stimulation,
            NeedKind::Environment, NeedKind::Health, NeedKind::Hygiene, NeedKind::Bathroom,
        ];
        assert!(missing_welfare_need_kinds(&kinds).is_empty());
        let incomplete = [NeedKind::Hunger, NeedKind::Reproduction];
        let missing = missing_welfare_need_kinds(&incomplete);
        assert_eq!(missing.len(), 10);
        assert!(missing.contains(&NeedKind::Thirst));
        assert!(!missing.contains(&NeedKind::Hunger));
        assert!(!missing.contains(&NeedKind::Reproduction));
    }
}

#[cfg(test)]
mod classic_need_initialization_tests {
    use super::*;

    fn reproduction_need(range: [u16; 2]) -> SpeciesNeed {
        SpeciesNeed {
            kind: NeedKind::Reproduction,
            initial_wellness_permille_range: range,
            wellness_adjustment_per_update_q16: 0,
            cessation_wellness_threshold: Some(700),
            trigger_wellness_threshold: Some(200),
            critical_wellness_threshold: None,
            display_wellness_threshold: None,
            pressing_wellness_threshold: None,
            advanced: false,
            preferences: Vec::new(),
        }
    }

    #[test]
    fn successive_absolute_need_updates_keep_the_last_value_and_trigger() {
        let need = reproduction_need([400, 600]);
        let mut value = 500 * Q16_ONE;
        let mut triggers = NeedTriggerState(1);
        let rank = REPRODUCTION_TRIGGER_INDEX;
        assert_eq!(apply_absolute_need(&mut value, &mut triggers, rank, &need, 100 * Q16_ONE), Some(100));
        assert_eq!(triggers.0, 1 | (1 << rank));
        assert_eq!(apply_absolute_need(&mut value, &mut triggers, rank, &need, 800 * Q16_ONE), Some(800));
        assert_eq!(value, 800 * Q16_ONE);
        assert_eq!(triggers.0, 1);
        assert_eq!(apply_absolute_need(&mut value, &mut triggers, rank, &need, i32::MAX), None);
        assert_eq!(value, MAX_NEED_Q16);
    }

    #[test]
    fn initial_need_sampling_is_deterministic_and_bounded() {
        let mut first = DeterministicRng::from_raw([42, 55]);
        let mut second = first;
        for range in [[400, 600], [0, 1000], [65535, 65535], [900, 100]] {
            let need = reproduction_need(range);
            let a = sample_initial_need(&mut first, &need);
            let b = sample_initial_need(&mut second, &need);
            assert_eq!(a, b);
            assert!((0..=MAX_NEED_Q16).contains(&a));
        }
        assert_eq!(first, second);
    }
}
