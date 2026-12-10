#!/usr/bin/env python3
"""Compile classic regression harnesses together, then run each required filter."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time

WORKSPACE = Path(__file__).resolve().parents[2]
FILTERS = {
    "openzt2_game": (
        "test_reporter_tests",
    ),
    "openzt2_game_assets": (
        "classic_guest_policy_tests",
        "building_lowers_its_node_parented_model_binders",
        "classic_guest_head_inherits_model_from_family_binder",
        "species_precedence_tests",
        "classic_adoption_tests",
        "saved_context_catalogue_tests",
        "saved_context_normalization_tests",
        "direct_and_wrapped_saved_contexts_produce_the_same_map_metadata",
        "classic_japanese_locale_tests",
        "classic_gameplay_cursor_tests",
        "classic_ui_sound_alias_tests",
        "classic_purchase_row_template_tests",
        "classic_foliage_lod_switch_tests",
        "classic_type_list_lowers_to_available_adopt_row_document",
        "animal_purchase_family_tests",
        "classic_cursor_string_type_lowers_to_existing_cursor_action",
        "classic_inherited_footprint_tests",
        "classic_child_footprint_tests",
        "classic_gate_post_model_aliases_preserve_exact_winners",
        "classic_model_alias_tests",
        "classic_archive_byte_cache_tracks_overlay_revision",
        "classic_loose_source_reads_do_not_cache_outdated_contents",
        "classic_exact_loose_source_shadows_archive_basename_alias",
        "classic_texture_alias_tests",
        "classic_compatible_image_path_tests",
        "classic_terrain_material_tests",
        "classic_legacy_emission_window_tests",
        "classic_legacy_particle_basis_tests",
        "classic_legacy_particle_size_tests",
        "classic_first_person_camera_tests",
        "classic_sampler_preserves_mixed_filters_and_no_mipmap_mode",
        "classic_observed_model_aliases_preserve_exact_winners",
        "classic_crocodile_egg_icon_alias_uses_exact_existing_texture",
        "classic_crate_icons_use_shared_original_icon",
        "classic_jungle_gate_post_uses_matching_tall_fence",
        "classic_missing_audio_variants_preserve_exact_winners",
        "classic_missing_wetland_cue_tests",
        "classic_footstep_fallback_tests",
        "optional_web_message_audio_tests",
        "classic_image_path_spacing_tests",
        "classic_challenge_role_tests",
        "classic_theme_fallback_tests",
        "classic_audio_tests",
        "classic_missing_animal_overlay_is_optional_but_shell_is_not",
        "classic_present_overlay_and_uc_missing_overlay_are_not_skipped",
        "classic_standalone_localization_entry_is_not_lost",
        "classic_inline_localized_spacing_survives_lowering",
        "classic_localized_format_tests",
        "japanese_classic_catalogue_overrides_english_and_preserves_fallback",
        "malformed_catalogue_does_not_hide_valid_localisation",
    ),
    "openzt2_audio": (
        "classic_placement_sound_tests",
        "classic_audio_weight_tests",
    ),
    "openzt2_animals": (
        "classic_offer_visibility_tests",
        "explicitly_named_sex_neutral_young_model_resolves_to_concrete_sex",
        "adoption_transaction_tests",
        "adoption_inventory_integrity_tests",
        "classic_animal_consumption_rechecks_target_world_membership",
        "classic_fractional_need_threshold_tests",
        "classic_need_initialization_tests",
    ),
    "openzt2_session": (
        "classic_single_offer_layout_keeps_the_existing_two_option_snapshot_format",
        "classic_saved_manager_tests",
        "classic_saved_admissions_open_preserves_boolean_spellings",
        "classic_saved_economy_indexes_and_validates_all_component_months",
        "economy_uses_current_zoo_cash_and_preserves_carried_visitors",
    ),
    "z2f": (
        "classic_truncated_xml_tests",
        "classic_observed_xml_syntax_tests",
        "classic_reference_resolution_prefers_concrete_paths_over_global_aliases",
        "classic_script_resolution_prefers_local_bytecode",
        "classic_renderer_preference_preserves_explicit_gltf_models",
        "blue_fang_renderer_model_prefers_bfb_and_retains_nif_fallback",
        "unresolved_qualified_source_reference_uses_its_unique_basename",
        "classic_utf16_xml_tests",
    ),
    "openzt2_ui": (
        "world_choice_row_spacing_tests",
        "classic_splash_prompt_tests",
        "classic_deferred_list_count_tests",
    ),
    "openzt2_information": (
        "adoption_activation_integrity_tests",
        "classic_catalogue_visual_tests",
    ),
    "openzt2_zoo_state": (
        "classic_guest_range_tests",
        "classic_guest_memory_capacity_tests",
        "classic_finance_history_rejects_backward_months_and_negative_visitors",
    ),
    "openzt2_zoo_staff": (
        "classic_staff_assignments_clear_cross_world_relationships_only",
        "classic_staff_job_releases_cross_world_claim_but_preserves_live_request",
        "deleted_assignment_relationships_are_cleared",
        "missing_staff_releases_assignment_and_preserves_live_request",
        "classic_stale_staff_job_does_not_block_a_current_world_request",
        "distinct_tokens_and_tokenless_requests_dedupe_separately",
        "same_batch_jobs_spawn_in_first_seen_message_order",
    ),
    "openzt2_construction": (
        "classic_construction_history_tests",
        "classic_construction_payment_result_tests",
        "classic_domain_acknowledgements_cannot_precede_payment_authorization",
        "multi_domain_commit_waits_for_every_expected_acknowledgement",
        "partial_domain_failure_enters_typed_rollback",
    ),
    "openzt2_terrain": (
        "classic_terrain_delta_bounds_tests",
        "terrain_sample_rectangle_before_and_after_round_trip_is_exact",
        "region_merge_undo_restores_the_same_source_entity_and_override",
    ),
    "openzt2_economy": (
        "classic_service_cancellation_tests",
        "classic_service_payment_ownership_tests",
        "classic_timed_service_settlement_requires_current_reservation_and_live_facility",
        "classic_admission_payment_refuses_stale_world_phase_and_duplicate_operations",
        "repeated_paid_gate_arrivals_enter_visiting_after_one_atomic_payment",
        "behavior_owned_service_reservation_gate_tests",
        "behavior_owned_service_settlement_gate_tests",
        "repeated_transaction_operation_is_settled_exactly_once",
    ),
    "openzt2_world": (
        "node_attachment_tests",
        "classic_animation_sound_selection_tests",
        "classic_particle_dictionary_tests",
    ),
    "openzt2_player_controls": (
        "camera_calculation_tests",
        "classic_camera_focus_tests",
        "classic_held_camera_rotation_tests",
        "classic_mouse_look_rate_integrates_equal_distance_at_different_frame_rates",
        "first_person_view_angle_integration_tests",
    ),
    "openzt2_visitors": (
        "guest_arrival_grid_tests",
        "guest_arrival_eligibility_tests",
        "classic_guest_spawn_probability_tests",
        "guest_destination_world_tests",
        "guest_navigation_result_ownership_tests",
        "classic_guest_task_target_tests",
        "guest_target_eligibility::tests",
        "classic_fame_tests",
        "delay_tests",
        "entrance_displacement_follows_the_gate_and_stops_inside_the_map",
    ),
}
# Staff's unit tests now include explicit classic regression filters.
COMPILE_ONLY = ()
RESULT = re.compile(r"test result: ok\. ([1-9][0-9]*) passed; 0 failed;")


def test_pass_count(output):
    match = RESULT.search(output)
    if not match:
        raise RuntimeError("Regression filter ran no passing tests")
    return int(match.group(1))


def collect_artifact(message, selected, binaries, linked_paths):
    if message.get("reason") == "build-script-executed":
        for value in message.get("linked_paths", []):
            # Cargo uses kind=path for native link search paths.
            kind, separator, path = value.partition("=")
            linked_paths.add(Path(path if separator else kind))
    if (message.get("reason") == "compiler-artifact"
            and message.get("package_id") in selected
            and message.get("profile", {}).get("test")
            and "lib" in message.get("target", {}).get("kind", [])
            and message.get("executable")):
        name = selected[message["package_id"]]
        binary = Path(message["executable"])
        if name in binaries and binaries[name] != binary:
            raise RuntimeError(f"Multiple unit-test executables for {name}")
        binaries[name] = binary


def compile_tests(target, profile):
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=WORKSPACE))
    packages = {package["name"]: package for package in metadata["packages"]}
    names = (*FILTERS, *COMPILE_ONLY)
    selected = {packages[name]["id"]: name for name in names}
    command = ["cargo", "test", "--locked", "--profile", profile, "--target", target,
               "--lib", "--no-run", "--message-format=json-render-diagnostics", "--timings"]
    for name in names:
        command.extend(("-p", name))
    binaries = {}
    linked_paths = set()
    with subprocess.Popen(command, cwd=WORKSPACE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8", errors="replace") as process:
        for line in process.stdout:
            try:
                message = json.loads(line)
            except json.JSONDecodeError:
                print(line, end="", flush=True)
                continue
            if isinstance(message, dict):
                collect_artifact(message, selected, binaries, linked_paths)
        if process.wait():
            raise subprocess.CalledProcessError(process.returncode, command)
    missing = set(names) - binaries.keys()
    if missing:
        raise RuntimeError(f"Missing unit-test executables: {sorted(missing)}")
    target_root = Path(metadata["target_directory"]).resolve()
    # Cargo adds build-script link paths below target/ to the loader search path.
    runtime_paths = sorted(path.resolve() for path in linked_paths
                           if path.resolve().is_relative_to(target_root) and path.is_dir())
    native = os.environ.get("OPENZT2_NATIVE_DEPENDENCY_DIR")
    if native:
        runtime_paths.append(Path(native) / "bin")
    return packages, binaries, runtime_paths


def run_regressions(target, profile):
    start = time.monotonic()
    packages, binaries, runtime_paths = compile_tests(target, profile)
    compile_seconds = time.monotonic() - start
    print(f"Combined regression compilation: {compile_seconds:.1f}s", flush=True)
    test_start = time.monotonic()
    passed = 0
    filters = 0
    for package, required_filters in FILTERS.items():
        binary = binaries[package]
        env = os.environ.copy()
        env["PATH"] = os.pathsep.join([str(binary.parent), str(binary.parent.parent),
                                     *(str(path) for path in runtime_paths),
                                     env.get("PATH", "")])
        cwd = Path(packages[package]["manifest_path"]).parent
        for required_filter in required_filters:
            print(f"::group::{package} / {required_filter}", flush=True)
            result = subprocess.run([str(binary), required_filter], cwd=cwd, env=env,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                    text=True, encoding="utf-8", errors="replace")
            print(result.stdout, end="", flush=True)
            print("::endgroup::", flush=True)
            result.check_returncode()
            try:
                passed += test_pass_count(result.stdout)
            except RuntimeError as error:
                raise RuntimeError(f"{package} / {required_filter}: {error}") from error
            filters += 1
    test_seconds = time.monotonic() - test_start
    summary = (f"### Classic regressions ({profile})\n"
               f"- Combined compilation: {compile_seconds:.1f}s\n"
               f"- Filter execution: {test_seconds:.1f}s\n"
               f"- {filters} filters, {passed} passing tests\n")
    print(summary, flush=True)
    if summary_path := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary_path, "a", encoding="utf-8") as output:
            output.write(summary)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True)
    parser.add_argument("--profile", choices=("release", "classic-ci"), required=True)
    args = parser.parse_args()
    run_regressions(args.target, args.profile)


if __name__ == "__main__":
    main()
