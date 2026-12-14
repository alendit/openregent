//! The view scrolled each drawn frame by the window's edge, as the
//! original's (`regent_core::view::map::pan`), and, with
//! `[enhancements] smooth_arrows`, by held arrow keys through the same
//! ramp (W, A, S and D too with `[ui] wasd_scroll`). Else the
//! arrows step once a key event (`map_keys`).
//!
//! ```text
//!  cursor in the window, within pan::EDGE of its edge ─┐
//!  held arrows (smooth_arrows)                         ├─> ±scroll_speed per axis
//!                                                      └─> pan::Ramp, real time ──> the view
//! ```
//!
//! None under a menu or once the game ends (the original's app states 7
//! and 8), nor while a panel control is held. No edge while a drag
//! ([`drag`]) holds the map;
//! whether the original's stops in its own middle drag (`MapDrag`) is
//! not known.
//! Hovering a panel stops nothing: the original's edge is the window's.
//! Past the window there is no cursor to read (winit reports it left),
//! so `-edgescroll`'s reach does not arise.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::EguiContexts;

use regent_core::view::map::map_keys::{self, Key};
use regent_core::view::map::pan::{self, Reach};
use regent_draw::stage::{Drag, View};

use crate::files::config::Settings;
use crate::game::seen::Watch;
use crate::input::hotkey::{self, Scrolling};
use crate::panel::Panels;
use crate::ui::{Covered, on_map};

/// The ramp's state, a game's.
#[derive(Resource, Default)]
pub struct Ramp(pan::Ramp);

/// The arrow keys and their directions, x right and y down.
const ARROWS: [(KeyCode, (i32, i32)); 4] = [
    (KeyCode::ArrowLeft, (-1, 0)),
    (KeyCode::ArrowRight, (1, 0)),
    (KeyCode::ArrowUp, (0, -1)),
    (KeyCode::ArrowDown, (0, 1)),
];

/// The held arrows' delta, WASD's too under `scrolling`: `speed` toward
/// each axis's net direction.
fn held(keys: &ButtonInput<KeyCode>, scrolling: Scrolling, speed: i32) -> (i32, i32) {
    let wasd = keys
        .get_pressed()
        .filter_map(|key| hotkey::wasd(*key, scrolling))
        .filter_map(|code| match map_keys::of(code) {
            Some(Key::Scroll(x, y)) => Some((x, y)),
            _ => None,
        });
    let (x, y) = ARROWS
        .iter()
        .filter(|(key, _)| keys.pressed(*key))
        .map(|(_, way)| *way)
        .chain(wasd)
        .fold((0, 0), |(x, y), (dx, dy)| (x + dx, y + dy));

    (x.signum() * speed, y.signum() * speed)
}

/// The map moved by a drag begun on it, over the panels too, until let
/// go or a menu opens ([`Drag`]).
#[allow(
    clippy::needless_pass_by_value,
    reason = "a Bevy system takes its parameters by value"
)]
pub fn drag(
    window: Single<&Window, With<PrimaryWindow>>,
    (buttons, keys): (Res<ButtonInput<MouseButton>>, Res<ButtonInput<KeyCode>>),
    (covered, panels): (Res<Covered>, Res<Panels>),
    (mut view, mut drag): (ResMut<View>, ResMut<Drag>),
) {
    if panels.state.options.open.is_some() {
        *drag = Drag::default();
    } else {
        let moved = drag.follow((&buttons, &keys), window.cursor_position(), |at| {
            on_map(&view, &covered, at)
        });

        // Written only on a move: `View` drives the ground's redraw.
        if moved != Vec2::ZERO {
            view.drag(moved);
        }
    }
}

/// The window edge's delta, `speed` toward the cursor's; none while
/// `drag` holds the map, which it would push back.
fn edge(window: &Window, drag: &Drag, speed: i32) -> (i32, i32) {
    #[allow(clippy::cast_possible_truncation, reason = "window pixels")]
    let size = (window.width() as i32, window.height() as i32);

    #[allow(clippy::cast_possible_truncation, reason = "window pixels")]
    window
        .cursor_position()
        .filter(|_| !drag.held())
        .map_or((0, 0), |at| {
            pan::edge((at.x as i32, at.y as i32), size, Reach::Near, speed)
        })
}

/// The edge's delta, else the arrows', per axis.
const fn joined(edge: i32, arrows: i32) -> i32 {
    if edge == 0 { arrows } else { edge }
}

/// The view moved by this frame's ramped edge and arrows.
#[allow(
    clippy::needless_pass_by_value,
    reason = "a Bevy system takes its parameters by value"
)]
pub fn scroll(
    window: Single<&Window, With<PrimaryWindow>>,
    (keys, time): (Res<ButtonInput<KeyCode>>, Res<Time<Real>>),
    mut contexts: EguiContexts,
    (settings, panels, seen): (Res<Settings>, Res<Panels>, Watch),
    (mut view, mut ramp, drag): (ResMut<View>, ResMut<Ramp>, Res<Drag>),
) {
    let (using, typing) = contexts.ctx_mut().map_or((false, false), |ctx| {
        (ctx.egui_is_using_pointer(), ctx.egui_wants_keyboard_input())
    });
    let menu = panels.state.options.open.is_some() || seen.ended;

    // As the original skips its edge pass: the ramp not stepped.
    if menu || using {
        return;
    }

    let speed = settings.ui.scroll();
    let edge = edge(&window, &drag, speed);
    let arrows = if settings.enhancements.smooth_arrows && !typing {
        held(&keys, Scrolling::of(&settings), speed)
    } else {
        (0, 0)
    };

    // Real time: a paused game scrolls alike.
    let ms = time.delta_secs() * 1000.0;
    let push = (joined(edge.0, arrows.0), joined(edge.1, arrows.1));
    let step = Vec2::from(ramp.0.step(ms, push));

    // Written only on a move: `View` drives the ground's redraw.
    if step != Vec2::ZERO {
        // A drag moves the picture; a scroll moves the view.
        view.drag(-step);
    }
}

/// The ramp and the drag, a game's.
pub fn plugin(app: &mut App) {
    use crate::game::scope::Scoped as _;

    app.per_game::<Ramp>().per_game::<Drag>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_arrows_point_the_net_way() {
        let mut keys = ButtonInput::<KeyCode>::default();

        assert_eq!(held(&keys, Scrolling::Arrows, 32), (0, 0));

        keys.press(KeyCode::ArrowLeft);
        keys.press(KeyCode::ArrowDown);
        assert_eq!(held(&keys, Scrolling::Arrows, 32), (-32, 32));

        keys.press(KeyCode::ArrowRight);
        assert_eq!(held(&keys, Scrolling::Arrows, 48), (0, 48));
    }

    #[test]
    fn held_wasd_scrolls_only_when_on() {
        let mut keys = ButtonInput::<KeyCode>::default();

        keys.press(KeyCode::KeyA);
        keys.press(KeyCode::KeyW);
        assert_eq!(held(&keys, Scrolling::Arrows, 32), (0, 0));
        assert_eq!(held(&keys, Scrolling::ArrowsAndWasd, 32), (-32, -32));

        keys.press(KeyCode::ArrowRight);
        assert_eq!(held(&keys, Scrolling::ArrowsAndWasd, 32), (0, -32));
    }

    /// As on the quest map (`menu::paint`). Only a drag that pans: a
    /// left one alone selects.
    #[test]
    fn the_windows_edge_scrolls_nothing_while_a_drag_pans() {
        let mut window = Window::default();

        window.set_cursor_position(Some(Vec2::new(2.0, window.height() / 2.0)));

        let pushed = |key: Option<KeyCode>, button: Option<MouseButton>| {
            let mut keys = ButtonInput::default();
            let mut buttons = ButtonInput::default();

            if let Some(key) = key {
                keys.press(key);
            }

            if let Some(button) = button {
                buttons.press(button);
            }

            let mut drag = Drag::default();

            drag.follow((&buttons, &keys), window.cursor_position(), |_| true);
            edge(&window, &drag, 32)
        };
        let shift = Some(KeyCode::ShiftLeft);
        let left = Some(MouseButton::Left);

        assert_eq!(pushed(None, None), (-32, 0));
        assert_eq!(pushed(None, left), (-32, 0));
        assert_eq!(pushed(shift, None), (-32, 0));

        assert_eq!(pushed(None, Some(MouseButton::Middle)), (0, 0));
        assert_eq!(pushed(shift, left), (0, 0));
    }

    /// Where a middle drag took the view, the cursor at each of `path`
    /// in turn, pressed at the first. The mouse itself moves 10 px right
    /// a frame, as it does on past the edge that stops the cursor.
    ///
    /// ```text
    ///  0        700  800
    ///  +---------+----+
    ///  |   map   | ## |  ## a panel
    ///  +---------+----+
    /// ```
    fn dragged(path: &[Vec2]) -> Vec2 {
        use bevy::input::mouse::MouseMotion;

        let mut app = App::new();

        app.add_message::<MouseMotion>()
            .insert_resource(View {
                zoom: 1.0,
                rect: Some(Rect::new(0.0, 0.0, 700.0, 600.0)),
                ..default()
            })
            .init_resource::<Covered>()
            .init_resource::<Drag>()
            .init_resource::<Panels>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, super::drag);

        let mut window = Window::default();

        window.resolution.set(800.0, 600.0);

        let window = app.world_mut().spawn((window, PrimaryWindow)).id();

        for (frame, at) in path.iter().enumerate() {
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();

            buttons.clear();

            if frame == 0 {
                buttons.press(MouseButton::Middle);
            } else {
                app.world_mut().write_message(MouseMotion {
                    delta: Vec2::new(10.0, 0.0),
                });
            }

            app.world_mut()
                .get_mut::<Window>(window)
                .expect("the window")
                .set_cursor_position(Some(*at));
            app.update();
        }

        app.world().resource::<View>().pan
    }

    /// The map follows the cursor, over a panel too, and stops where the
    /// cursor does: at the screen's edge.
    #[test]
    fn a_drag_follows_the_cursor_to_the_screens_edge() {
        let on = |x| Vec2::new(x, 300.0);

        assert_eq!(dragged(&[on(600.0), on(650.0)]), Vec2::new(-50.0, 0.0));
        assert_eq!(
            dragged(&[on(600.0), on(690.0), on(750.0)]),
            Vec2::new(-150.0, 0.0)
        );
        assert_eq!(
            dragged(&[on(600.0), on(799.0), on(799.0), on(799.0)]),
            Vec2::new(-199.0, 0.0)
        );
    }

    /// A drag begun on a panel is the panel's, on the map after too.
    #[test]
    fn a_drag_begun_on_a_panel_does_not_pan() {
        let path = [750.0, 650.0, 600.0].map(|x| Vec2::new(x, 300.0));

        assert_eq!(dragged(&path), Vec2::ZERO);
    }

    #[test]
    fn the_edge_overrides_the_arrows_on_its_axis() {
        assert_eq!(joined(0, 32), 32);
        assert_eq!(joined(-32, 32), -32);
        assert_eq!(joined(32, 0), 32);
    }
}
