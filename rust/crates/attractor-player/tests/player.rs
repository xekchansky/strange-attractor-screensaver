//! Deterministic stepping, healing, resizing and rendering of one player.

use std::collections::HashMap;

use attractor_core::{
    AttractorDescriptor, AttractorSelection, DebugConfig, SimulationHealthIssue, SplitMix64, State,
    TraceColorMode, catalog,
};
use attractor_gpu::{GpuContext, lit_pixels};
use attractor_player::{
    HealthChecks, OverlayParts, Player, PlayerError, PlayerOptions, RestartOutcome, TickEvent,
};
use attractor_view::{TrailGeometry, Vector3};

const FRAME_INTERVAL: f64 = 1.0 / 60.0;

fn validated_catalog() -> Vec<AttractorDescriptor> {
    catalog::bundled_validation()
        .expect("catalog decodes")
        .valid
}

fn lorenz() -> AttractorSelection {
    let catalog = catalog::bundled().expect("catalog decodes");
    DebugConfig::selection("lorenz", &catalog).expect("lorenz builds")
}

fn pinned_options() -> PlayerOptions {
    PlayerOptions {
        camera_azimuth: Some(0.0),
        camera_elevation: Some(0.0),
        heal_automatically: false,
        width: 320,
        height: 240,
        overlay_scale: 1.0,
        ..PlayerOptions::default()
    }
}

fn player(seed: u64, options: PlayerOptions) -> Player {
    Player::new(
        lorenz(),
        validated_catalog(),
        options,
        SplitMix64::new(seed),
    )
    .expect("the player builds")
}

fn free_camera_options() -> PlayerOptions {
    PlayerOptions {
        heal_automatically: false,
        width: 320,
        height: 240,
        overlay_scale: 1.0,
        ..PlayerOptions::default()
    }
}

fn run_frames(seed: u64, warmup: usize, frames: usize, options: PlayerOptions) -> TrailGeometry {
    let mut player = player(seed, options);
    player.warm_up(warmup).expect("warm-up stays healthy");
    for _ in 0..frames {
        player.tick(FRAME_INTERVAL).expect("frame advances");
    }
    player.geometry().clone()
}

#[test]
fn the_same_seed_produces_the_same_geometry() {
    let first = run_frames(7, 200, 5, pinned_options());
    let second = run_frames(7, 200, 5, pinned_options());
    assert_eq!(first.positions(), second.positions());
    assert_eq!(first.colors(), second.colors());
    assert_eq!(first.indices(), second.indices());
    assert!(!first.is_empty());
}

#[test]
fn a_long_stall_is_clamped_like_the_swift_scene() {
    // A wake-up hands the player the whole sleep duration. The scheduler and
    // the camera both work on the clamped interval, so that frame is exactly
    // the frame a normal 0.1 s interval would have produced.
    let mut stalled = player(11, pinned_options());
    let mut regular = player(11, pinned_options());
    stalled.tick(60.0).expect("the stalled frame advances");
    regular.tick(0.1).expect("the regular frame advances");
    assert_eq!(
        stalled.geometry().positions(),
        regular.geometry().positions()
    );
    assert_eq!(stalled.geometry().colors(), regular.geometry().colors());
    assert_eq!(stalled.camera_azimuth(), regular.camera_azimuth());
}

#[test]
fn different_seeds_produce_different_cameras() {
    // The camera azimuth is drawn from the same seeded source, so different
    // seeds must orbit to different sides and orient the ribbon differently.
    let first = run_frames(1, 50, 1, free_camera_options());
    let second = run_frames(2, 50, 1, free_camera_options());
    assert_ne!(first.positions(), second.positions());
}

#[test]
fn an_explicit_camera_angle_wins_over_the_seeded_draw() {
    let player = player(9, pinned_options());
    assert_eq!(player.camera_azimuth(), 0.0);
    assert_eq!(player.camera_elevation(), 0.0);
}

#[test]
fn frames_advance_the_simulation_and_refresh_the_geometry() {
    let mut player = player(3, pinned_options());
    player.warm_up(100).expect("warm-up stays healthy");
    assert_eq!(player.frames_simulated(), 0);
    let before = player.geometry().vertex_count();
    let event = player.tick(FRAME_INTERVAL).expect("frame advances");
    assert_eq!(event, TickEvent::Advanced);
    assert_eq!(player.frames_simulated(), 1);
    assert!(player.geometry().vertex_count() >= before);
}

#[test]
fn a_zero_frame_interval_still_rebuilds_the_frame() {
    let mut player = player(4, pinned_options());
    player.warm_up(10).expect("warm-up stays healthy");
    let state = player.state();
    player.tick(0.0).expect("a zero interval is safe");
    assert_eq!(player.frames_simulated(), 1);
    assert_eq!(player.state(), state);
}

#[test]
fn a_non_finite_frame_interval_refreshes_without_stepping() {
    let mut player = player(6, pinned_options());
    player.warm_up(10).expect("warm-up stays healthy");
    let state = player.state();
    for interval in [f64::NAN, f64::NEG_INFINITY, -1.0] {
        player.tick(interval).expect("a bad interval is ignored");
    }
    assert_eq!(player.frames_simulated(), 3);
    assert_eq!(player.state(), state);
    assert!(player.camera_azimuth().is_finite());
    assert_eq!(player.elapsed_seconds(), 0.0);
}

#[test]
fn the_player_exposes_the_overlay_and_projection() {
    let mut player = player(5, pinned_options());
    player.warm_up(10).expect("warm-up stays healthy");
    player.tick(FRAME_INTERVAL).expect("frame advances");

    let overlay = player.overlay();
    assert!(overlay.lines().len() >= 5);
    assert_eq!(overlay.lines()[0], "Lorenz");

    let projection = player.view_projection(4.0 / 3.0);
    let state = player.state();
    let clip = projection.project(Vector3::new(state.x, state.y, state.z));
    assert!(
        clip[3] > 0.0,
        "the current point must be in front of the camera"
    );
    let depth = clip[2] / clip[3];
    assert!((0.0..=1.0).contains(&depth), "clip depth {depth}");
}

#[test]
fn a_fixed_point_run_is_reported_when_healing_is_off() {
    let mut selection = lorenz();
    // Lorenz's origin is an equilibrium: without a perturbation nothing moves.
    selection.initial_state = State::new(0.0, 0.0, 0.0);
    let mut player = Player::new(
        selection,
        validated_catalog(),
        pinned_options(),
        SplitMix64::new(1),
    )
    .expect("the player builds");
    match player.warm_up(1_500) {
        Err(PlayerError::Unhealthy(issue)) => {
            assert_eq!(issue, attractor_core::SimulationHealthIssue::Collapsed)
        }
        other => panic!("expected a collapsed run, got {other:?}"),
    }
}

#[test]
fn a_degenerate_run_is_replaced_when_healing_is_on() {
    let mut selection = lorenz();
    selection.initial_state = State::new(0.0, 0.0, 0.0);
    let options = PlayerOptions {
        heal_automatically: true,
        ..pinned_options()
    };
    let mut player = Player::new(selection, validated_catalog(), options, SplitMix64::new(2))
        .expect("the player builds");

    let mut event = TickEvent::Advanced;
    for _ in 0..5_000 {
        event = player.tick(0.1).expect("healing keeps the run going");
        if event != TickEvent::Advanced {
            break;
        }
    }
    assert_eq!(
        event,
        TickEvent::Restarted,
        "the collapsed run must be replaced"
    );
    assert!(player.frames_simulated() > 0);
}

#[test]
fn the_chosen_colour_mode_survives_a_heal() {
    let mut selection = lorenz();
    selection.initial_state = State::new(0.0, 0.0, 0.0);
    selection.settings.color_mode = TraceColorMode::Trail;
    let options = PlayerOptions {
        heal_automatically: true,
        color_mode: Some(TraceColorMode::Age),
        ..pinned_options()
    };
    let mut player = Player::new(selection, validated_catalog(), options, SplitMix64::new(2))
        .expect("the player builds");
    assert_eq!(player.selection().settings.color_mode, TraceColorMode::Age);

    let mut event = TickEvent::Advanced;
    for _ in 0..5_000 {
        event = player.tick(0.1).expect("healing keeps the run going");
        if event != TickEvent::Advanced {
            break;
        }
    }
    assert_eq!(
        event,
        TickEvent::Restarted,
        "the collapsed run must be replaced"
    );
    assert_eq!(
        player.selection().settings.color_mode,
        TraceColorMode::Age,
        "the user's colour mode must outlive the heal"
    );
}

#[test]
fn a_heal_stays_inside_the_restart_catalog() {
    let mut selection = lorenz();
    selection.initial_state = State::new(0.0, 0.0, 0.0);
    let only_aizawa: Vec<_> = validated_catalog()
        .into_iter()
        .filter(|descriptor| descriptor.id == "aizawa")
        .collect();
    let options = PlayerOptions {
        heal_automatically: true,
        ..pinned_options()
    };
    let mut player = Player::new(selection, only_aizawa, options, SplitMix64::new(2))
        .expect("the player builds");

    let mut event = TickEvent::Advanced;
    for _ in 0..5_000 {
        event = player.tick(0.1).expect("healing keeps the run going");
        if event != TickEvent::Advanced {
            break;
        }
    }
    assert_eq!(event, TickEvent::Restarted);
    assert_eq!(player.selection().descriptor.id, "aizawa");
}

#[test]
fn restarts_are_limited_and_deferred() {
    let options = PlayerOptions {
        heal_automatically: true,
        ..pinned_options()
    };
    let mut player = player(11, options);
    for _ in 0..3 {
        assert_eq!(
            player.restart().expect("the restart runs"),
            RestartOutcome::Restarted
        );
    }
    match player.restart().expect("the limiter still answers") {
        RestartOutcome::Blocked {
            retry_after_seconds,
        } => assert!(
            retry_after_seconds > 0.0 && retry_after_seconds <= 10.0,
            "retry after {retry_after_seconds}"
        ),
        other => panic!("expected a blocked restart, got {other:?}"),
    }

    // Once the limiter window has elapsed, restarts are allowed again.
    for _ in 0..120 {
        player.tick(0.1).expect("the healthy run advances");
    }
    assert_eq!(
        player.restart().expect("the restart runs"),
        RestartOutcome::Restarted
    );
}

#[test]
fn resizing_updates_the_frame_size_and_rejects_zero() {
    let mut player = player(1, pinned_options());
    assert_eq!(player.size(), (320, 240));
    player.resize(640, 480, 2.0).expect("the resize applies");
    assert_eq!(player.size(), (640, 480));
    assert!(matches!(
        player.resize(0, 480, 1.0),
        Err(PlayerError::Gpu(_))
    ));
    assert_eq!(player.size(), (640, 480));
}

#[test]
fn a_rendered_frame_is_not_blank() {
    let context = match GpuContext::new() {
        Ok(context) => context,
        Err(error) => {
            eprintln!("skipping the render test: {error}");
            return;
        }
    };
    let mut player = player(
        42,
        PlayerOptions {
            overlay_scale: 2.0,
            ..pinned_options()
        },
    );
    player.warm_up(5_000).expect("warm-up stays healthy");
    for _ in 0..60 {
        player.tick(FRAME_INTERVAL).expect("frame advances");
    }
    let pixels = player.render(&context).expect("the frame renders");
    assert_eq!(pixels.len(), 320 * 240 * 4);
    assert!(lit_pixels(&pixels) > 0, "the ribbon must draw ink");

    player
        .resize(160, 120, 1.0)
        .expect("the renderer accepts a resize");
    let pixels = player.render(&context).expect("the resized frame renders");
    assert_eq!(pixels.len(), 160 * 120 * 4);
    assert!(lit_pixels(&pixels) > 0, "the resized ribbon must draw ink");
}

#[test]
fn hiding_the_overlay_inks_fewer_pixels_than_showing_it() {
    let context = match GpuContext::new() {
        Ok(context) => context,
        Err(error) => {
            eprintln!("skipping the overlay test: {error}");
            return;
        }
    };
    let mut shown = player(
        42,
        PlayerOptions {
            overlay_scale: 2.0,
            ..pinned_options()
        },
    );
    let mut hidden = player(
        42,
        PlayerOptions {
            overlay_scale: 2.0,
            show_overlay: false,
            ..pinned_options()
        },
    );
    for player in [&mut shown, &mut hidden] {
        player.warm_up(5_000).expect("warm-up stays healthy");
        for _ in 0..60 {
            player.tick(FRAME_INTERVAL).expect("frame advances");
        }
    }
    let shown_pixels = lit_pixels(&shown.render(&context).expect("frame renders"));
    let hidden_pixels = lit_pixels(&hidden.render(&context).expect("frame renders"));
    assert!(shown_pixels > 0, "the ribbon must draw ink");
    assert!(
        hidden_pixels < shown_pixels,
        "the overlay must add ink: {hidden_pixels} hidden vs {shown_pixels} shown"
    );
}

fn player_with_colour_speed(seed: u64, speed: f64) -> Player {
    let mut selection = lorenz();
    selection.settings = attractor_core::SimulationSettings::new(
        selection.settings.step_size,
        selection.settings.simulation_speed,
        selection.settings.camera_rotation_speed,
        speed,
        selection.settings.trail_length,
        selection.settings.color_mode,
    );
    Player::new(
        selection,
        validated_catalog(),
        pinned_options(),
        SplitMix64::new(seed),
    )
    .expect("the player builds")
}

#[test]
fn the_trail_colour_speed_shifts_the_gradient() {
    let still = run_frames(5, 50, 30, pinned_options());
    let mut player = player_with_colour_speed(5, 0.2);
    player.warm_up(50).expect("warm-up stays healthy");
    for _ in 0..30 {
        player.tick(FRAME_INTERVAL).expect("frame advances");
    }
    let moved = player.geometry();
    assert_eq!(still.positions(), moved.positions());
    assert_ne!(
        still.colors(),
        moved.colors(),
        "a non-zero trail colour speed must shift the gradient"
    );
}

fn explosive_selection() -> AttractorSelection {
    let catalog = catalog::bundled().expect("catalog decodes");
    let parameters = HashMap::from([
        ("a".to_string(), 10.0),
        ("b".to_string(), 8.0 / 3.0),
        ("r".to_string(), 1.0e9),
    ]);
    DebugConfig::selection_with("lorenz", &catalog, parameters, None).expect("the selection builds")
}

#[test]
fn study_mode_stops_on_divergence_without_committing_the_bad_state() {
    let mut player = Player::new(
        explosive_selection(),
        validated_catalog(),
        pinned_options(),
        SplitMix64::new(1),
    )
    .expect("the player builds");
    player.set_health(HealthChecks::DivergenceOnly { limit: 1_000.0 }, false);

    let mut verdict = None;
    for _ in 0..200 {
        match player.tick(FRAME_INTERVAL) {
            Ok(_) => {}
            Err(PlayerError::Unhealthy(issue)) => {
                verdict = Some(issue);
                break;
            }
            Err(error) => panic!("unexpected error: {error}"),
        }
    }

    assert!(matches!(
        verdict,
        Some(SimulationHealthIssue::Diverged | SimulationHealthIssue::NonFinite)
    ));
    let state = player.state();
    assert!(
        state.x.abs() <= 1_000.0 && state.y.abs() <= 1_000.0 && state.z.abs() <= 1_000.0,
        "the rejected state must not be committed: {state:?}"
    );
}

#[test]
fn applying_settings_keeps_the_orbit_and_changes_step_and_capacity() {
    let mut player = player(1, pinned_options());
    for _ in 0..10 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    let before = player.state();

    let mut settings = player.selection().settings;
    settings.step_size = 0.004;
    settings.trail_length = 4;
    player.apply_settings(settings).expect("the settings apply");

    assert_eq!(player.state(), before, "the orbit continues");
    assert_eq!(player.selection().settings, settings);
    player.tick(FRAME_INTERVAL).expect("the frame advances");
    assert!(
        player.geometry().point_count() <= 4,
        "the trail capacity follows the settings"
    );
}

#[test]
fn invalid_settings_are_rejected_without_changing_the_player() {
    let mut player = player(1, pinned_options());
    player.tick(FRAME_INTERVAL).expect("the frame advances");
    let before = player.selection().settings;
    let state = player.state();

    let mut settings = before;
    settings.step_size = 0.0;
    let error = player
        .apply_settings(settings)
        .expect_err("zero step is invalid");

    assert!(matches!(error, PlayerError::Settings(_)));
    assert_eq!(player.selection().settings, before);
    assert_eq!(player.state(), state);
}

#[test]
fn restarting_the_orbit_returns_to_the_initial_state_and_keeps_the_selection() {
    let mut player = player(1, pinned_options());
    for _ in 0..20 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    let settings = player.selection().settings;
    let parameters = player.selection().parameters.clone();
    assert_ne!(player.state(), player.selection().initial_state);

    player.restart_orbit().expect("the orbit restarts");

    assert_eq!(player.state(), player.selection().initial_state);
    assert!(player.geometry().point_count() <= 1);
    assert_eq!(player.selection().settings, settings);
    assert_eq!(player.selection().parameters, parameters);
}

fn lorenz_parameters(player: &Player) -> HashMap<String, f64> {
    player.selection().parameters.clone()
}

#[test]
fn applying_parameters_changes_the_field_and_keeps_the_state() {
    let mut control = player(1, pinned_options());
    let mut player = player(1, pinned_options());
    for _ in 0..10 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    let state = player.state();
    let mut parameters = lorenz_parameters(&player);
    parameters.insert("r".to_string(), 30.0);
    player
        .apply_parameters(&parameters)
        .expect("the parameters apply");

    assert_eq!(player.state(), state, "the orbit continues");
    assert_eq!(player.selection().parameters, parameters);

    for _ in 0..10 {
        control.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    for _ in 0..10 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
        control.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    assert_ne!(player.state(), control.state(), "the field changed");
}

#[test]
fn invalid_parameters_are_rejected_without_changing_the_player() {
    let mut player = player(1, pinned_options());
    let before = lorenz_parameters(&player);

    let mut missing = before.clone();
    missing.remove("r");
    assert!(matches!(
        player.apply_parameters(&missing),
        Err(PlayerError::Parameters(_))
    ));

    let mut unknown = before.clone();
    unknown.insert("nope".to_string(), 1.0);
    assert!(matches!(
        player.apply_parameters(&unknown),
        Err(PlayerError::Parameters(_))
    ));

    let mut non_finite = before.clone();
    non_finite.insert("r".to_string(), f64::NAN);
    assert!(matches!(
        player.apply_parameters(&non_finite),
        Err(PlayerError::Parameters(_))
    ));

    assert_eq!(player.selection().parameters, before);
}

#[test]
fn the_overlay_parts_limit_what_the_player_shows() {
    let mut player = player(1, pinned_options());
    player.set_overlay_parts(OverlayParts {
        name: true,
        ..OverlayParts::EMPTY
    });
    assert_eq!(player.overlay().lines(), ["Lorenz"]);

    player.set_overlay_parts(OverlayParts::EMPTY);
    assert_eq!(player.overlay().text(), "");
}
