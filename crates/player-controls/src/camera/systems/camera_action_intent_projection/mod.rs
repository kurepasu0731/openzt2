use bevy::prelude::*;

use crate::input::input_execution_types::DeviceControlAxes;
use openzt2_interface_state::input::input_types::{ActionRequest, ActionSource};
use openzt2_interface_state::input::input_types::GameAction;
use openzt2_interface_state::input::input_types::PrimaryPointerInputState;
use openzt2_zoo_state::construction::construction_tool_and_placement_policy_types::ConstructionTool;

use super::super::camera_runtime_state_types::CameraMode;
use super::super::camera_runtime_state_types::CameraMouseLook;
use super::super::camera_runtime_state_types::ZooCamera;
use super::super::math::queue_wheel_zoom;
use super::super::math::WheelZoomQueue;
use crate::camera::camera_execution_types::CameraIntent;

pub(crate) fn project_camera_actions_into_camera_intent(
    mut actions: MessageReader<ActionRequest>,
    axes: Res<DeviceControlAxes>,
    pointer: Res<PrimaryPointerInputState>,
    tool: Res<ConstructionTool>,
    placement_policy: Res<openzt2_zoo_state::construction::construction_tool_and_placement_policy_types::ConstructionPlacementPolicy>,
    capture: Res<openzt2_interface_state::ui::pointer_capture_types::UiPointerCapture>,
    mut cameras: Query<
        (
            &mut CameraIntent,
            &CameraMode,
            Has<CameraMouseLook>,
            Has<openzt2_interface_state::photos::photo_capture_types::PhotoMode>,
        ),
        With<ZooCamera>,
    >,
) {
    let mut digital_turn = if axes.turn.is_finite() { axes.turn } else { 0.0 };
    let construction_owns_rotation = matches!(*tool, ConstructionTool::Place(_))
        || matches!(*tool, ConstructionTool::Fence(_))
            && placement_policy.fence_shape != openzt2_zoo_state::construction::construction_tool_and_placement_policy_types::FencePlacementShape::Freeform;
    if construction_owns_rotation {
        digital_turn = 0.0;
    }
    let mut digital_zoom = 0.0;
    for request in actions.read() {
        // Device held axes already represent these actions. Preserve only
        // synthetic one-shot requests here, avoiding first-frame double input.
        if request.source != ActionSource::System {
            continue;
        }
        match request.action {
            GameAction::RotateLeft if !construction_owns_rotation => digital_turn -= 1.0,
            GameAction::RotateRight if !construction_owns_rotation => digital_turn += 1.0,
            GameAction::ZoomIn => digital_zoom += 1.0,
            GameAction::ZoomOut => digital_zoom -= 1.0,
            _ => {}
        }
    }

    let turn = digital_turn.clamp(-1.0, 1.0);
    let mouse_turn = if axes.look.is_finite() { axes.look } else { Vec2::ZERO };
    let zoom = (axes.zoom + digital_zoom).clamp(-1.0, 1.0);
    for (mut intent, mode, mouse_look, photo_mode) in &mut cameras {
        if !photo_mode {
            intent.photo_zoom_in_command = false;
            intent.photo_zoom_out_command = false;
        }
        if *mode == CameraMode::Overhead {
            let ui_directions = [
                intent.ui_pan.y.max(0.0),
                (-intent.ui_pan.y).max(0.0),
                intent.ui_pan.x.max(0.0),
                (-intent.ui_pan.x).max(0.0),
            ];
            intent.pan_directions =
                std::array::from_fn(|index| axes.pan_directions[index].max(ui_directions[index]));
            intent.turn = (turn + intent.ui_turn).clamp(-1.0, 1.0) + mouse_turn.x;
            intent.pitch = if mouse_look { -mouse_turn.y } else { 0.0 };
            intent.zoom = (zoom + intent.ui_zoom).clamp(-1.0, 1.0);
            if capture.wheel
                == openzt2_interface_state::ui::pointer_capture_types::UiWheelCapture::World
            {
                queue_wheel_zoom(&mut intent.wheel_zoom, pointer.wheel_y);
            }
        } else {
            intent.pan_directions = [0.0; 4];
            intent.turn = 0.0;
            intent.pitch = 0.0;
            intent.zoom = 0.0;
            intent.wheel_zoom = WheelZoomQueue::Idle;
        }
    }
}


#[cfg(test)]
mod classic_held_camera_rotation_tests {
    use super::*;
    use openzt2_game_data::AssetId;
    use openzt2_interface_state::ui::pointer_capture_types::UiPointerCapture;
    use openzt2_zoo_state::construction::construction_tool_and_placement_policy_types::ConstructionPlacementPolicy;

    #[test]
    fn held_turn_survives_multiple_frames_but_construction_owns_rotation() {
        let mut app = App::new();
        app.init_resource::<DeviceControlAxes>()
            .init_resource::<PrimaryPointerInputState>()
            .init_resource::<ConstructionTool>()
            .init_resource::<ConstructionPlacementPolicy>()
            .init_resource::<UiPointerCapture>()
            .add_message::<ActionRequest>()
            .add_systems(Update, project_camera_actions_into_camera_intent);
        let camera = app.world_mut().spawn((ZooCamera, CameraMode::Overhead, CameraIntent::default())).id();
        app.world_mut().resource_mut::<DeviceControlAxes>().turn = 1.0;
        app.world_mut().write_message(ActionRequest {
            action: GameAction::RotateRight,
            source: ActionSource::KeyboardMouse,
        });
        for _ in 0..3 {
            app.update();
            assert_eq!(app.world().get::<CameraIntent>(camera).unwrap().turn, 1.0);
        }
        *app.world_mut().resource_mut::<ConstructionTool>() = ConstructionTool::Place(AssetId::default());
        app.update();
        assert_eq!(app.world().get::<CameraIntent>(camera).unwrap().turn, 0.0);
        *app.world_mut().resource_mut::<ConstructionTool>() = ConstructionTool::Inspect;
        app.world_mut().resource_mut::<DeviceControlAxes>().turn = -1.0;
        app.update();
        assert_eq!(app.world().get::<CameraIntent>(camera).unwrap().turn, -1.0);
        app.world_mut().resource_mut::<DeviceControlAxes>().turn = 0.0;
        app.update();
        assert_eq!(app.world().get::<CameraIntent>(camera).unwrap().turn, 0.0);
    }
}
