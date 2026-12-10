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


#[cfg(test)]
mod classic_camera_focus_tests {
    use super::*;

    #[test]
    fn mouse_capture_releases_on_focus_loss_and_returns_on_refocus() {
        let mut app = App::new();
        app.add_systems(Update, project_camera_mouse_look_onto_primary_window_cursor);
        let window = app.world_mut().spawn((
            Window { focused: true, ..default() },
            PrimaryWindow,
            CursorOptions::default(),
        )).id();
        let camera = app.world_mut().spawn((ZooCamera, CameraMouseLook)).id();
        app.update();
        let cursor = app.world().get::<CursorOptions>(window).expect("cursor");
        assert_eq!(cursor.grab_mode, CursorGrabMode::Locked);
        assert!(!cursor.visible);

        app.world_mut().get_mut::<Window>(window).expect("window").focused = false;
        app.update();
        let cursor = app.world().get::<CursorOptions>(window).expect("cursor");
        assert_eq!(cursor.grab_mode, CursorGrabMode::None);
        assert!(cursor.visible);

        app.world_mut().get_mut::<Window>(window).expect("window").focused = true;
        app.update();
        assert_eq!(app.world().get::<CursorOptions>(window).expect("cursor").grab_mode, CursorGrabMode::Locked);
        app.world_mut().entity_mut(camera).remove::<CameraMouseLook>();
        app.update();
        assert_eq!(app.world().get::<CursorOptions>(window).expect("cursor").grab_mode, CursorGrabMode::None);
    }
}
