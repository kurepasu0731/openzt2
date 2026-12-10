use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use super::super::camera_runtime_state_types::CameraMouseLook;
use super::super::camera_runtime_state_types::ZooCamera;

/// Hides and locks the primary window cursor while mouse-look is active.
pub(crate) fn project_camera_mouse_look_onto_primary_window_cursor(
    cameras: Query<(), (With<ZooCamera>, With<CameraMouseLook>)>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut was_active: Local<bool>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else {
        return;
    };
    // Release the OS cursor when focus is lost; restore the requested look
    // mode only after the game regains focus.
    let active = window.focused && !cameras.is_empty();
    if active == *was_active {
        return;
    }
    cursor.visible = !active;
    cursor.grab_mode = if active {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    *was_active = active;
}
