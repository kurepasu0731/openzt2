use bevy::prelude::*;

use openzt2_interface_state::input::input_types::GameAction;

use super::gamepad_input_translation::apply_radial_gamepad_dead_zone;
use super::input_types::GameActionInputBindings;
use super::input_types::InputChord;

#[test]
fn original_wasd_and_arrow_pan_aliases_are_both_bound() {
    let bindings = GameActionInputBindings::default();
    let up = bindings
        .entries
        .iter()
        .find(|binding| binding.action == GameAction::NavigateUp)
        .expect("up binding");
    assert_eq!(
        up.primary,
        InputChord::KeyPair(KeyCode::KeyW, KeyCode::ArrowUp)
    );
}

#[test]
fn dead_zone_rejects_noise_and_preserves_analog_magnitude() {
    assert_eq!(
        apply_radial_gamepad_dead_zone(Vec2::new(0.05, -0.05)),
        Vec2::ZERO
    );
    let output = apply_radial_gamepad_dead_zone(Vec2::new(0.6, 0.0));
    assert!(output.x > 0.0 && output.x < 1.0);
    assert_eq!(output.y, 0.0);
}


#[test]
fn classic_mouse_look_rate_integrates_equal_distance_at_different_frame_rates() {
    use super::keyboard_and_mouse_input_translation::mouse_look_rate;
    let total = Vec2::new(1920.0, -960.0);
    let expected = total / (32.0 * 60.0);
    for frames in [30, 60, 144, 240] {
        let dt = 1.0 / frames as f32;
        let mut integrated = Vec2::ZERO;
        for _ in 0..frames {
            integrated += mouse_look_rate(total / frames as f32, dt) * dt;
        }
        assert!(integrated.abs_diff_eq(expected, 1e-5), "{frames} Hz: {integrated:?}");
    }
    assert_eq!(mouse_look_rate(Vec2::ONE, 0.0), Vec2::ZERO);
    assert_eq!(mouse_look_rate(Vec2::ONE, f32::NAN), Vec2::ZERO);
    assert_eq!(mouse_look_rate(Vec2::splat(f32::INFINITY), 0.016), Vec2::ZERO);
}
