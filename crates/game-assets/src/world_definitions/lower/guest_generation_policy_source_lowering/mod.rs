use super::world_definition_lowering_tables::WorldDefinitionLoweringTables;
use super::world_definition_source_value_reading_and_conversion::{
    array_required, element_bool, money_cents, percent_permille, required_bool,
    required_element_number, required_number, seconds_ns,
};
use crate::source_document::resolved_source_record_index::{BindError, RecordView};
use crate::source_document::source_document_semantic_name::canonicalize_source_document_record_key;
use openzt2_game_data::world_definitions::behavior_selection_policy::BehaviorSelectionPolicy;
use openzt2_game_data::world_definitions::guest_simulation_definitions::{
    GuestGenerationPolicy, GuestNeedSurveyPolicy, GuestNeedSurveySignals, GuestPriceAdjustment,
    GuestSpeciesAdjustment,
};

pub(super) fn bind_guest_policy(
    record: &RecordView<'_, '_>,
    output: &mut WorldDefinitionLoweringTables,
) -> Result<(), BindError> {
    if output.document.guest_generation.is_some() {
        return Err(BindError::record(
            record,
            "duplicate resolved ZTAIGuestMgr policy",
        ));
    }
    let ai_policy = record
        .find_resolved_source_record_by_reference("ai/ztai.xml")
        .and_then(|policy| policy.descendant_named("General"))
        .ok_or_else(|| BindError::record(record, "guest policy is missing ai/ztai.xml General"))?;
    let minimum_score: f32 = required_element_number(&ai_policy, &["LowScore"])?;
    let outside_range_need_value: f32 =
        required_element_number(&ai_policy, &["OutsideRangeNeedValue"])?;
    if !minimum_score.is_finite() || !outside_range_need_value.is_finite() {
        return Err(BindError::record(
            record,
            "non-finite behavior selection policy",
        ));
    }
    let behavior_selection_policy = BehaviorSelectionPolicy {
        enabled: element_bool(&ai_policy, &["AI_On"], true)?,
        minimum_score,
        outside_range_need_value,
        rejected_target_retry_interval: required_element_number(
            &ai_policy,
            &["BadEntityClearInterval"],
        )?,
        rejected_target_retry_interval_cap: required_element_number(
            &ai_policy,
            &["BadEntityClearIntervalCap"],
        )?,
    };
    let need_adjustment_interval: u32 =
        required_element_number(&ai_policy, &["StateThinkerInterval"])?;
    let need_adjustment_delay_steps = need_adjustment_interval
        .checked_mul(2)
        .filter(|steps| *steps > 0)
        .ok_or_else(|| BindError::record(record, "invalid StateThinkerInterval"))?;
    let need_adjustments_enabled = element_bool(&ai_policy, &["Need_Adjust_On"], true)?;
    let need_adjustment = openzt2_game_data::world_definitions::need_adjustment::NeedAdjustmentPolicy {
        enabled: need_adjustments_enabled,
        delay_steps: need_adjustment_delay_steps,
    };
    let mut price_adjustments = Vec::new();
    for container in record.children_named(&["ZTSpawnPriceEffects"]) {
        for adjustment in container.element_children().filter(|child| {
            canonicalize_source_document_record_key(child.name.as_str()) == "bfpercentadjust"
        }) {
            price_adjustments.push(GuestPriceAdjustment {
                percent_range: [
                    required_element_number(&adjustment, &["PercentRangeMin"])?,
                    required_element_number(&adjustment, &["PercentRangeMax"])?,
                ],
                percent_delta: required_element_number(&adjustment, &["PercentDelta"])?,
                percent_adjustment: required_element_number(&adjustment, &["PercentAdjust"])?,
            });
        }
    }
    let species = record
        .children_named(&["ZTSpawnAnimalEffects"])
        .first()
        .copied()
        .ok_or_else(|| BindError::record(record, "ZTAIGuestMgr is missing ZTSpawnAnimalEffects"))?;
    let needs = record
        .children_named(&["ZTSpawnNeedEffects"])
        .first()
        .copied()
        .ok_or_else(|| BindError::record(record, "ZTAIGuestMgr is missing ZTSpawnNeedEffects"))?;
    let monitored = needs
        .element_children()
        .find(|child| {
            canonicalize_source_document_record_key(child.name.as_str()) == "ztmonitoredneeds"
        })
        .ok_or_else(|| {
            BindError::record(record, "ZTSpawnNeedEffects is missing ZTMonitoredNeeds")
        })?;
    let mut monitored_signals = GuestNeedSurveySignals::EMPTY;
    for signal in monitored.attribute_names() {
        let signal = match canonicalize_source_document_record_key(signal).as_str() {
            "hunger" => GuestNeedSurveySignals::HUNGER,
            "thirst" => GuestNeedSurveySignals::THIRST,
            "dessert" => GuestNeedSurveySignals::DESSERT,
            "gift" => GuestNeedSurveySignals::GIFT,
            "bathroom" => GuestNeedSurveySignals::BATHROOM,
            value => {
                return Err(BindError::record(
                    record,
                    format!("unsupported monitored guest survey signal {value}"),
                ));
            }
        };
        monitored_signals = monitored_signals.with_additional_signals(signal);
    }
    let minimum_delay = seconds_ns(required_number(record, &["MinDelaySecs"])?, record)?;
    let maximum_delay = seconds_ns(required_number(record, &["MaxDelaySecs"])?, record)?;
    if minimum_delay > maximum_delay {
        return Err(BindError::record(record, "guest generation minimum delay exceeds maximum"));
    }
    let rarity_thresholds: [u16; 2] = if record.value(&["RareThreshold", "UncommonThreshold"]).is_none() {
        [0, 0]
    } else {
        [
            required_number(record, &["RareThreshold"])?,
            required_number(record, &["UncommonThreshold"])?,
        ]
    };
    if rarity_thresholds[0] > rarity_thresholds[1] || rarity_thresholds[1] > 100 {
        return Err(BindError::record(record, "guest rarity thresholds must be ordered within 0..100"));
    }
    let guest_generation = GuestGenerationPolicy {
        enabled: required_bool(record, &["On"])?,
        use_test_type: required_bool(record, &["UseAITestType"])?,
        maximum_guests_base: required_number(record, &["MaxGuestsBase"])?,
        maximum_guests_per_half_star: required_number::<u32>(record, &["MaxGuestsPerStar"])? / 2,
        spawn_at_entrance: required_bool(record, &["SpawnAtEntrance"])?,
        arrival_offset_m: array_required(record, &["DisplacementX", "DisplacementY"])?,
        departure_offset_m: array_required(record, &["DisplacementXLeave", "DisplacementYLeave"])?,
        delay_ns: [minimum_delay, maximum_delay],
        default_emitter_m: array_required(record, &["DefaultEmitterX", "DefaultEmitterY"])?,
        stagger: required_bool(record, &["StaggerXY"])?,
        stagger_square_m: required_number(record, &["StaggerSquare"])?,
        base_spawn_probability: required_number(record, &["BaseSpawnProbability"])?,
        minimum_spawn_rate: required_number(record, &["MinSpawnRate"])?,
        normal_admission_cents: [
            money_cents(required_number(record, &["NormalAdultAdmission"])?, record)?,
            money_cents(required_number(record, &["NormalChildAdmission"])?, record)?,
        ],
        fame_rate_increase_permille_per_half_star: percent_permille(
            required_number(record, &["ZooFamePercentRateIncreasePerStar"])?,
            record,
        )? / 2,
        // The 2004 manager does not divide guests into rarity buckets.
        // Zero thresholds keep the selection in the common bucket.
        rarity_thresholds,
        price_adjustments,
        species_adjustment: GuestSpeciesAdjustment {
            species_per_adjustment: required_element_number(&species, &["NumSpeciesPerAdjust"])?,
            percent_per_adjustment: required_element_number(
                &species,
                &["PercentAdjustPerNumSpecies"],
            )?,
            maximum_percent_adjustment: required_element_number(&species, &["MaxPercentAdjust"])?,
        },
        need_survey: GuestNeedSurveyPolicy {
            check_interval_ns: seconds_ns(
                required_element_number::<f64>(&needs, &["CriticalCheckInterval"])?.max(0.0),
                record,
            )?,
            maximum_critical_hits_per_month: required_element_number(
                &needs,
                &["MaxCriticalNeedHitsPerMonth"],
            )?,
            maximum_education_points_per_view: required_element_number(
                &needs,
                &["MaxEduPointsPerView"],
            )?,
            maximum_entertainment_points_per_view: required_element_number(
                &needs,
                &["MaxEntPointsPerView"],
            )?,
            monitored: monitored_signals,
        },
    };
    output.document.behavior_selection_policy = Some(behavior_selection_policy);
    output.document.need_adjustment = Some(need_adjustment);
    output.document.guest_generation = Some(guest_generation);
    Ok(())
}


#[cfg(test)]
mod classic_guest_policy_tests {
    use super::*;
    use crate::source_document::{
        blue_fang_source_document_parsing::parse_blue_fang_source_document,
        path::AssetPath,
        resolved_source_record_index::SourceIndex,
    };

    // Synthetic fixture exercising the old manager's shape, not shipped data.
    fn bind_fixture_into(rarity: &str, min_delay: u32, max_delay: u32, tables: &mut WorldDefinitionLoweringTables) -> Result<(), BindError> {
        let guest_xml = format!(
            r#"<ZTAIGuestMgr On="true" UseAITestType="false" MaxGuestsBase="30" MaxGuestsPerStar="20" SpawnAtEntrance="true" DisplacementX="0" DisplacementY="-20" DisplacementXLeave="0" DisplacementYLeave="-20" MinDelaySecs="{min_delay}" MaxDelaySecs="{max_delay}" DefaultEmitterX="10" DefaultEmitterY="10" StaggerXY="false" StaggerSquare="2" BaseSpawnProbability="0" MinSpawnRate=".15" NormalAdultAdmission="24.0" NormalChildAdmission="12.0" ZooFamePercentRateIncreasePerStar="4" {rarity}>
                <ZTSpawnPriceEffects><BFPercentAdjust PercentRangeMin="0" PercentRangeMax="100" PercentDelta="0" PercentAdjust="0"/></ZTSpawnPriceEffects>
                <ZTSpawnAnimalEffects NumSpeciesPerAdjust="0" PercentAdjustPerNumSpecies="0" MaxPercentAdjust="0"/>
                <ZTSpawnNeedEffects CriticalCheckInterval="4" MaxCriticalNeedHitsPerMonth="3" MaxEduPointsPerView="2" MaxEntPointsPerView="3"><ZTMonitoredNeeds hunger="" thirst=""/></ZTSpawnNeedEffects>
            </ZTAIGuestMgr>"#
        );
        let guest = parse_blue_fang_source_document(AssetPath::new("ai/guestmgr.xml"), guest_xml.as_bytes()).unwrap();
        let ai = parse_blue_fang_source_document(
            AssetPath::new("ai/ztai.xml"),
            br#"<ZTAIMgr><General AI_On="1" LowScore="0" OutsideRangeNeedValue="0" BadEntityClearInterval="10" BadEntityClearIntervalCap="100" StateThinkerInterval="12" Need_Adjust_On="1"/></ZTAIMgr>"#,
        ).unwrap();
        let documents = [guest, ai];
        let index = SourceIndex::build(&documents).unwrap();
        let record = index.document_root("ai/guestmgr.xml").unwrap();
        bind_guest_policy(&record, tables)
    }

    fn bind_fixture(rarity: &str, min_delay: u32, max_delay: u32) -> Result<WorldDefinitionLoweringTables, BindError> {
        let mut tables = WorldDefinitionLoweringTables::default();
        bind_fixture_into(rarity, min_delay, max_delay, &mut tables)?;
        Ok(tables)
    }

    #[test]
    fn classic_guest_manager_without_rarity_uses_common_bucket() {
        let tables = bind_fixture("", 1, 6).unwrap();
        let policy = tables.document.guest_generation.unwrap();
        assert_eq!(policy.rarity_thresholds, [0, 0]);
        assert_eq!(policy.delay_ns, [1_000_000_000, 6_000_000_000]);
        assert_eq!(policy.maximum_guests_base, 30);
        assert_eq!(policy.maximum_guests_per_half_star, 10);
        assert_eq!(policy.base_spawn_probability, 0.0);
        assert_eq!(policy.minimum_spawn_rate, 0.15);
        assert_eq!(policy.normal_admission_cents, [2400, 1200]);
        assert_eq!(policy.species_adjustment.species_per_adjustment, 0);
        assert!(tables.document.need_adjustment.is_some());
        assert!(tables.document.behavior_selection_policy.is_some());
    }

    #[test]
    fn explicit_rarity_is_preserved_and_incomplete_rarity_is_rejected() {
        let tables = bind_fixture(r#"RareThreshold="5" UncommonThreshold="25""#, 1, 6).unwrap();
        assert_eq!(tables.document.guest_generation.unwrap().rarity_thresholds, [5, 25]);
        assert!(bind_fixture(r#"RareThreshold="5""#, 1, 6).is_err());
        assert!(bind_fixture(r#"RareThreshold="25" UncommonThreshold="5""#, 1, 6).is_err());
        assert!(bind_fixture(r#"RareThreshold="5" UncommonThreshold="101""#, 1, 6).is_err());
    }

    #[test]
    fn incomplete_guest_manager_leaves_all_policies_unpublished() {
        let mut tables = WorldDefinitionLoweringTables::default();
        assert!(bind_fixture_into(r#"RareThreshold="5""#, 1, 6, &mut tables).is_err());
        assert!(tables.document.guest_generation.is_none());
        assert!(tables.document.behavior_selection_policy.is_none());
        assert!(tables.document.need_adjustment.is_none());
        bind_fixture_into("", 1, 6, &mut tables).unwrap();
        assert!(tables.document.guest_generation.is_some());
    }

    #[test]
    fn reversed_guest_delay_range_is_rejected_instead_of_silently_clamped() {
        let Err(error) = bind_fixture("", 6, 1) else {
            panic!("reversed delay range must not be accepted");
        };
        assert!(error.message.contains("minimum delay exceeds maximum"));
    }
}
