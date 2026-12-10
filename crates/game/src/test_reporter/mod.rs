//! Opt-in local playtest capture. No global input hooks or network transfers.
use std::{
    collections::VecDeque,
    fmt::Write as _,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use bevy::{
    asset::UntypedAssetLoadFailedEvent,
    prelude::*,
    render::view::screenshot::{save_to_disk, Screenshot},
    time::Real,
    window::PrimaryWindow,
};
use openzt2_game_assets::application_lifecycle::GamePhase;
use openzt2_interface_state::{
    camera::{camera_control_message_types::{RestoreCameraMode, SetCameraMode},
        camera_runtime_state_types::{CameraMode, OverheadRig, ZooCamera},
        world_pointer_ray_types::WorldPointerRay},
    information::{
        catalogue_types::SelectedCatalogueEntry,
        entity_selection_types::{Inspectable, SelectedEntity},
    },
    immersive_modes::immersive_mode_message_types::{
        EnterImmersiveMode, ImmersiveModeEntered, ImmersiveModeExited, ImmersiveModeRejected,
    },
    input::input_types::{ActionRequest, PrimaryPointerInputState},
    ui::{authored_ui_activation_contracts::UiNodeActivated,
        authored_ui_node_projection_components::UiNodeId},
};
use openzt2_zoo_state::audio::audio_playback_message_types::{PlayAudioClip, PlayAudioCue, PlayPositionedAudioCue, StopAudioCue};

use openzt2_world_state::{
    animation_graph::animation_presentation_relationship_types::AnimationPresentationOwner,
    animation_playback::animation_playback_controller_types::AnimationPlaybackController,
};
use openzt2_zoo_state::{
    animal_lifecycle::types::{Animal, AnimalVariant, SpeciesHandle},
    locomotion::locomotion_types::{Destination, LocomotionMode, Route, Steering, Velocity},
};

const HISTORY_WINDOW: Duration = Duration::from_secs(60);
const MOTION_WINDOW: Duration = Duration::from_secs(15);
const MOTION_SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const MAX_MOTION_SAMPLES: usize = 150;
const MAX_POINTER_ANIMALS: usize = 3;
const ANIMAL_POINTER_RADIUS_M: f32 = 3.0;
const MAX_HISTORY: usize = 2048;
const MAX_UI_HISTORY: usize = 512;
const CATEGORIES: [(KeyCode, &str); 9] = [
    (KeyCode::Digit1, "render"),
    (KeyCode::Digit2, "texture-ui"),
    (KeyCode::Digit3, "camera-controls"),
    (KeyCode::Digit4, "first-person"),
    (KeyCode::Digit5, "audio"),
    (KeyCode::Digit6, "simulation"),
    (KeyCode::Digit7, "performance"),
    (KeyCode::Digit8, "pass"),
    (KeyCode::F8, "other"),
];

#[derive(Resource)]
struct Reporter {
    directory: PathBuf,
    started: Instant,
    history: VecDeque<(Duration, String)>,
    ui_history: VecDeque<(Duration, String)>,
    motion_history: VecDeque<(Duration, String)>,
    last_sample: Duration,
    last_motion_sample: Duration,
    last_capture: Option<Duration>,
    sequence: u32,
    frames: u32,
    frame_sum: f32,
    frame_max: f32,
}

impl Reporter {
    fn push(&mut self, elapsed: Duration, detail: String) {
        self.history.push_back((elapsed, detail));
        self.prune(elapsed);
    }

    fn push_ui(&mut self, elapsed: Duration, detail: String) {
        self.ui_history.push_back((elapsed, detail));
        self.prune(elapsed);
    }

    fn prune(&mut self, elapsed: Duration) {
        while self.ui_history.front().is_some_and(|(at, _)| {
            elapsed.saturating_sub(*at) > HISTORY_WINDOW || self.ui_history.len() > MAX_UI_HISTORY
        }) {
            let _ = self.ui_history.pop_front();
        }
        while self.history.front().is_some_and(|(at, _)| {
            elapsed.saturating_sub(*at) > HISTORY_WINDOW || self.history.len() > MAX_HISTORY
        }) {
            let _ = self.history.pop_front();
        }
    }
}

pub(super) fn install(app: &mut App) {
    let Some(directory) = std::env::var_os("OPENZT2_TEST_REPORT_DIR") else {
        return;
    };
    let directory = PathBuf::from(directory);
    if directory.as_os_str().is_empty() {
        return;
    }
    if let Err(error) = std::fs::create_dir_all(&directory) {
        error!("Test reporter disabled: {error}");
        return;
    }
    info!("Test reporter active: Ctrl+Shift+1..8 or Ctrl+Shift+F8");
    app.insert_resource(Reporter {
        directory,
        started: Instant::now(),
        history: VecDeque::new(),
            ui_history: VecDeque::new(),
            motion_history: VecDeque::new(),
        last_sample: Duration::ZERO,
            last_motion_sample: Duration::ZERO,
        last_capture: None,
        sequence: 0,
        frames: 0,
        frame_sum: 0.0,
        frame_max: 0.0,
    })
    .add_systems(Last, (record_domain_events, record_immersive_mode_events, record_selected_animal_motion, record_and_capture).chain());
}

fn category(keys: &ButtonInput<KeyCode>) -> Option<&'static str> {
    if !(keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight))
        || !(keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight))
        || keys.pressed(KeyCode::AltLeft)
        || keys.pressed(KeyCode::AltRight)
    {
        return None;
    }
    CATEGORIES.iter().find_map(|(key, name)| keys.just_pressed(*key).then_some(*name))
}

#[allow(clippy::too_many_arguments)]
fn record_domain_events(
    mut report: ResMut<Reporter>,
    mut ui: MessageReader<UiNodeActivated>,
    nodes: Query<&UiNodeId>,
    mut cues: MessageReader<PlayAudioCue>,
    mut positioned: MessageReader<PlayPositionedAudioCue>,
    mut clips: MessageReader<PlayAudioClip>,
    mut stops: MessageReader<StopAudioCue>,
    mut failures: MessageReader<UntypedAssetLoadFailedEvent>,
) {
    let elapsed = report.started.elapsed();
    for event in ui.read() {
        report.push_ui(elapsed, format!("ui activation {event:?} authored={:?}", nodes.get(event.node).ok()));
    }
    for event in cues.read() {
        report.push(elapsed, format!("audio request {event:?}"));
    }
    for event in positioned.read() {
        report.push(elapsed, format!("positioned audio request {event:?}"));
    }
    for event in clips.read() {
        report.push(elapsed, format!("clip request {event:?}"));
    }
    for event in stops.read() {
        report.push(elapsed, format!("audio stop {event:?}"));
    }
    for event in failures.read() {
        report.push(elapsed, format!("asset load failed {}: {}", event.path, event.error));
    }
}

fn record_immersive_mode_events(
    mut report: ResMut<Reporter>,
    mut requested: MessageReader<EnterImmersiveMode>,
    mut entered: MessageReader<ImmersiveModeEntered>,
    mut rejected: MessageReader<ImmersiveModeRejected>,
    mut exited: MessageReader<ImmersiveModeExited>,
) {
    let elapsed = report.started.elapsed();
    for event in requested.read() {
        report.push(elapsed, format!("immersive request {event:?}"));
    }
    for event in entered.read() {
        report.push(elapsed, format!("immersive entered {event:?}"));
    }
    for event in rejected.read() {
        report.push(elapsed, format!("immersive rejected {event:?}"));
        warn!(mode = ?event.mode, reason = ?event.reason, "Test reporter: immersive mode entry rejected");
    }
    for event in exited.read() {
        report.push(elapsed, format!("immersive exited {event:?}"));
    }
}

// Separate motion buffer: noisy UI actions cannot evict the samples.
#[allow(clippy::type_complexity)]
fn record_selected_animal_motion(
    mut report: ResMut<Reporter>,
    selection: Option<Res<SelectedEntity>>,
    pointer: Option<Res<WorldPointerRay>>,
    animals: Query<(
        Entity,
        &GlobalTransform,
        Option<&Velocity>,
        Option<&Steering>,
        Option<&Destination>,
        Option<&Route>,
        Option<&LocomotionMode>,
        Option<&SpeciesHandle>,
        Option<&AnimalVariant>,
    ), With<Animal>>,
    animations: Query<(Entity, &AnimationPlaybackController, Option<&AnimationPresentationOwner>)>,
) {
    let elapsed = report.started.elapsed();
    if elapsed.saturating_sub(report.last_motion_sample) < MOTION_SAMPLE_INTERVAL {
        return;
    }
    report.last_motion_sample = elapsed;
    while report.motion_history.front().is_some_and(|(at, _)| {
        elapsed.saturating_sub(*at) >= MOTION_WINDOW
    }) {
        let _ = report.motion_history.pop_front();
    }
    let selected = selection.and_then(|selection| selection.0).filter(|entity| animals.contains(*entity));
    let mut targets: Vec<(Entity, &str)> = selected.into_iter().map(|entity| (entity, "selected")).collect();
    // A tester may point at an animal without selecting it (reports 0014/15).
    // Record the closest few candidates to the world ray, not a claim that
    // they are actually picked; occlusion and animated bounds are not tested.
    if let Some(ray) = pointer.as_ref().and_then(|pointer| pointer.0) {
        let mut nearby = animals.iter().filter_map(|(entity, pose, ..)| {
            if Some(entity) == selected { return None; }
            let distance = forward_ray_distance_squared(ray.origin, *ray.direction, pose.translation())?;
            (distance <= ANIMAL_POINTER_RADIUS_M * ANIMAL_POINTER_RADIUS_M)
                .then_some((entity, distance))
        }).collect::<Vec<_>>();
        nearby.sort_unstable_by(|left, right| left.1.total_cmp(&right.1).then_with(|| left.0.to_bits().cmp(&right.0.to_bits())));
        targets.extend(nearby.into_iter().take(MAX_POINTER_ANIMALS).map(|(entity, _)| (entity, "near_pointer")));
    }
    if targets.is_empty() { return; }
    let mut sample = String::new();
    for (entity, source) in targets {
        let Ok((_, pose, velocity, steering, destination, route, mode, species, variant)) = animals.get(entity) else { continue; };
        let _ = write!(sample,
            " animal={entity:?} source={source} species={species:?} variant={variant:?} position={:?} rotation={:?} velocity={velocity:?} steering={steering:?} destination={destination:?} mode={mode:?}",
            pose.translation(), pose.rotation(),
        );
        if let Some(route) = route {
            let _ = write!(sample, " route_cursor={}/{} waypoint={:?}", route.cursor, route.points.len(), route.current());
        }
        for (controller, playback, owner) in &animations {
            if controller == entity || owner.is_some_and(|owner| owner.gameplay_entity == entity) {
                let _ = write!(sample, " controller={controller:?} clip={:?} elapsed_ms={} generation={} speed={} state={:?}",
                    playback.animation_clip_asset_key, playback.elapsed_milliseconds,
                    playback.playback_generation, playback.playback_speed_permille, playback.playback_state);
            }
        }
        sample.push_str(";");
    }
    report.motion_history.push_back((elapsed, sample));
    while report.motion_history.len() > MAX_MOTION_SAMPLES {
        let _ = report.motion_history.pop_front();
    }
}

fn forward_ray_distance_squared(origin: Vec3, direction: Vec3, position: Vec3) -> Option<f32> {
    let offset = position - origin;
    let depth = offset.dot(direction);
    if !depth.is_finite() || depth < 0.0 {
        return None;
    }
    let squared = (offset - direction * depth).length_squared();
    squared.is_finite().then_some(squared)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn record_and_capture(
    mut commands: Commands,
    mut report: ResMut<Reporter>,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    phase: Res<State<GamePhase>>,
    pointer: Option<Res<PrimaryPointerInputState>>,
    catalogue: Option<Res<SelectedCatalogueEntry>>,
    selected: Option<Res<SelectedEntity>>,
    inspectable: Query<&Inspectable>,
    cameras: Query<(Entity, &GlobalTransform, Option<&CameraMode>, Option<&OverheadRig>), With<ZooCamera>>,
    mut actions: MessageReader<ActionRequest>,
    mut camera_requests: MessageReader<SetCameraMode>,
    mut camera_returns: MessageReader<RestoreCameraMode>,
) {
    let elapsed = report.started.elapsed();
    report.prune(elapsed);
    let focused = windows.iter().any(|window| window.focused);
    // Only game-defined action messages are retained, never arbitrary typed text.
    for action in actions.read() {
        if focused {
            report.push(elapsed, format!("action {:?} {:?}", action.action, action.source));
        }
    }
    for request in camera_requests.read() {
        report.push(elapsed, format!("camera request {request:?}"));
    }
    for request in camera_returns.read() {
        report.push(elapsed, format!("camera return {request:?}"));
    }
    if focused {
        if let Some(pointer) = pointer.as_ref().filter(|pointer| pointer.available) {
            if pointer.just_pressed || pointer.just_released || pointer.wheel_y != 0.0 {
                report.push(elapsed, format!("pointer {:?} down={} up={} wheel={}", pointer.screen,
                    pointer.just_pressed, pointer.just_released, pointer.wheel_y));
            }
        }
    }
    let dt = time.delta_secs();
    report.frames = report.frames.saturating_add(1);
    report.frame_sum += dt;
    report.frame_max = report.frame_max.max(dt);
    let requested = focused.then(|| category(&keys)).flatten();
    let sample_due = elapsed.saturating_sub(report.last_sample) >= Duration::from_secs(1);
    if !sample_due && requested.is_none() {
        return;
    }

    let mut snapshot = format!("phase={:?}\n", phase.get());
    if let Some(selected) = selected.as_ref() {
        let _ = writeln!(snapshot, "selected_entity={:?}", selected.0);
        if let Some(entity) = selected.0 {
            if let Ok(target) = inspectable.get(entity) {
                let _ = writeln!(snapshot, "selected_definition={:?}", target.definition);
            }
        }
    }
    if let Some(catalogue) = catalogue.as_ref() {
        let _ = writeln!(snapshot, "selected_catalogue={:?}", catalogue.0);
    }
    if let Some(pointer) = pointer.as_ref().filter(|pointer| pointer.available) {
        let _ = writeln!(snapshot, "cursor={:?}", pointer.screen);
    }
    for (entity, pose, mode, rig) in &cameras {
        let _ = writeln!(snapshot, "camera={entity:?} mode={mode:?} position={:?} rotation={:?} rig={rig:?}",
            pose.translation(), pose.rotation());
    }
    let fps = if report.frame_sum > 0.0 {
        f64::from(report.frames) / f64::from(report.frame_sum)
    } else {
        0.0
    };
    let _ = writeln!(snapshot, "sample_fps={fps:.1} max_frame_ms={:.2}", report.frame_max * 1000.0);
    if sample_due {
        report.push(elapsed, snapshot.clone());
        report.last_sample = elapsed;
        report.frames = 0;
        report.frame_sum = 0.0;
        report.frame_max = 0.0;
    }
    let Some(category) = requested else { return; };
    // One GPU readback at a time in ordinary use; repeated key presses are debounced.
    if report.last_capture.is_some_and(|last| elapsed.saturating_sub(last) < Duration::from_secs(2)) {
        return;
    }
    report.last_capture = Some(elapsed);
    report.sequence = report.sequence.saturating_add(1);
    let directory = report.directory.join(format!("{:04}-{category}", report.sequence));
    let unix_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let mut body = format!("schema=1\ncategory={category}\nunix_ms={unix_ms}\nelapsed_ms={}\nversion={}\n\n{snapshot}\nRECENT GAME ACTIONS AND SAMPLES\n",
        elapsed.as_millis(), env!("CARGO_PKG_VERSION"));
    for (at, event) in &report.history {
        let _ = writeln!(body, "[{}ms] {event}", at.as_millis());
    }
    let _ = writeln!(body, "\nRECENT UI ACTIVATIONS (separate bounded history)");
    for (at, event) in &report.ui_history {
        let _ = writeln!(body, "[{}ms] {event}", at.as_millis());
    }
    if category == "simulation" {
        let _ = writeln!(body, "\nRECENT SELECTED AND NEAR-POINTER ANIMAL MOTION (100ms samples)");
        for (at, sample) in &report.motion_history {
            if elapsed.saturating_sub(*at) <= MOTION_WINDOW {
                let _ = writeln!(body, "[{}ms] {sample}", at.as_millis());
            }
        }
    }
    if let Err(error) = write_report(&directory, &body) {
        error!("Could not record test report: {error}");
        return;
    }
    info!(category, sequence = report.sequence, "TEST_REPORT recorded; screenshot requested");
    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(directory.join("screen.png")));
}

fn write_report(directory: &Path, body: &str) -> std::io::Result<()> {
    // Refuse to overwrite a previously recorded report.
    std::fs::create_dir(directory)?;
    std::fs::write(directory.join("state.txt"), body)
}

#[cfg(test)]
mod test_reporter_tests {
    use super::*;

    #[test]
    fn pointer_motion_candidates_exclude_animals_behind_the_camera() {
        assert_eq!(forward_ray_distance_squared(Vec3::ZERO, Vec3::Z, Vec3::new(1.0, 0.0, 8.0)), Some(1.0));
        assert_eq!(forward_ray_distance_squared(Vec3::ZERO, Vec3::Z, Vec3::NEG_Z), None);
        assert_eq!(forward_ray_distance_squared(Vec3::ZERO, Vec3::Z, Vec3::splat(f32::NAN)), None);
    }

    #[test]
    fn requires_modifier_chord_and_new_press() {
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::Digit1);
        assert_eq!(category(&keys), None);
        keys.press(KeyCode::ControlLeft);
        keys.press(KeyCode::ShiftRight);
        assert_eq!(category(&keys), Some("render"));
        keys.clear();
        assert_eq!(category(&keys), None);
        keys.press(KeyCode::Digit5);
        assert_eq!(category(&keys), Some("audio"));
        keys.press(KeyCode::AltLeft);
        assert_eq!(category(&keys), None);
    }

    #[test]
    fn history_is_bounded_in_time_and_count() {
        let mut reporter = Reporter {
            directory: PathBuf::new(),
            started: Instant::now(),
            history: VecDeque::new(),
            ui_history: VecDeque::new(),
            motion_history: VecDeque::new(),
            last_sample: Duration::ZERO,
            last_motion_sample: Duration::ZERO,
            last_capture: None,
            sequence: 0,
            frames: 0,
            frame_sum: 0.0,
            frame_max: 0.0,
        };
        for _ in 0..MAX_HISTORY + 10 {
            reporter.push(Duration::ZERO, "action".to_owned());
        }
        assert_eq!(reporter.history.len(), MAX_HISTORY);
        reporter.push(Duration::from_secs(61), "new".to_owned());
        assert_eq!(reporter.history.len(), 1);
        for _ in 0..MAX_UI_HISTORY + 10 {
            reporter.push_ui(Duration::from_secs(61), "ui".to_owned());
        }
        assert_eq!(reporter.ui_history.len(), MAX_UI_HISTORY);
        assert_eq!(reporter.history.len(), 1, "UI activity cannot evict other events");
        reporter.prune(Duration::from_secs(122));
        assert!(reporter.ui_history.is_empty());
        assert!(reporter.history.is_empty());
    }
}
