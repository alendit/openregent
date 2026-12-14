//! A scroll bar's geometry, shared by the panels and the menus
//! (`CYDialogScrollbarItem`, `docs/formats/panels.md`, scroll bars).
//!
//! ```text
//!  ┌──┐ up arrow, set
//!  │  │ ┐
//!  ├──┤ │ track: the thumb's top runs
//!  │()│ │ (pos − min) × track / (max − min) down it
//!  │  │ ┘
//!  └──┘ down arrow, set + 1
//! ```

use bevy_egui::egui::{Pos2, Rect, Response, Vec2, pos2, vec2};

/// The down arrow's set and the thumb's, past the bar's own.
pub const DOWN: i32 = 1;
pub const THUMB: i32 = 2;

/// An arrow's slot while pressed: pink (**Inferred** from the art; 2 to 5
/// are greyed).
pub const PRESSED: usize = 1;

/// How far a text taller than its box scrolls: 0 when it fits, and then
/// its bar shows neither arrows nor thumb.
#[must_use]
pub fn most(tall: f32, shown: f32) -> f32 {
    (tall - shown).max(0.0)
}

/// The parts of the rail's art, `INx1` of the expansion's art: the list
/// boxes' right edge, whose top and bottom hold the arrows' boxes
/// (`INx1` 1024 and 1026) and whose middle is the track (1025).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Top,
    Mid,
    Bottom,
}

impl Part {
    /// The set of `INx1` that holds it.
    #[must_use]
    pub const fn set(self) -> i32 {
        match self {
            Part::Top => 1024,
            Part::Mid => 1025,
            Part::Bottom => 1026,
        }
    }
}

/// One piece of the rail: rectangle `from`, in the pixels of `part`'s
/// picture, its top left at `at`. Never stretched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub part: Part,
    pub from: Rect,
    pub at: Pos2,
}

/// An end's cut, boxes and ornaments, as tall as the arrow's box (24)
/// and the curls under it (16).
const CAP: f32 = 40.0;

/// How far an end's cut starts in from the bar's end: the box is 24 high
/// in the arrow's 27.
const CAP_IN: f32 = 2.0;

/// The track's cut: its width, and the part of its picture used: as
/// tall as the picture, tiled.
const TRACK_WIDTH: f32 = 13.0;
const TRACK_TALL: f32 = 167.0;

/// Where in its picture each part is cut from, and how wide the ends
/// are; the track's cut lies this far in from the bar's left (the rail
/// of the list boxes, `APdc`'s, runs at the arrows' column).
const CAP_WIDTH: f32 = 26.0;
const TOP_FROM: Pos2 = pos2(20.0, 44.0);
const BOTTOM_FROM: Pos2 = pos2(6.0, 0.0);
const TRACK_FROM: Pos2 = pos2(12.0, 0.0);
const TRACK_AT: f32 = 6.0;

/// A bar this short has no room for both ends' ornaments: the arrows
/// cover its ends, the track runs under them.
const TWO_CAPS: f32 = 2.0 * CAP + 2.0 * CAP_IN;

/// The rail of bar `bar`, scrolled by `most`, as pieces of the art: the
/// ends as they are, the track tiled between them, so any bar length
/// shows no stretched piece. None where nothing scrolls (the bar is
/// hidden, [`pass`]). For a bar whose frame holds no rail: a frame that
/// does has it baked in, and gets none drawn over it.
///
/// ```text
///  ┌──┐ top: the up arrow's box, its curls   (1024, 26 × 40)
///  │  │
///  ├──┤ ┐
///  │  │ │ track, tiled                        (1025, 13 × 167)
///  ├──┤ ┘
///  │  │ bottom: the curls, the down arrow's box (1026, 26 × 40)
///  └──┘
/// ```
#[must_use]
pub fn rail(bar: Rect, most: f32) -> Vec<Cut> {
    if most > 0.0 {
        let capped = bar.height() >= TWO_CAPS;
        let (top, bottom) = (bar.top() + CAP_IN, bar.bottom() - CAP_IN);
        let (start, end) = if capped {
            (top + CAP, bottom - CAP)
        } else {
            (bar.top(), bar.bottom())
        };
        let cap = |part, from: Pos2, y| Cut {
            part,
            from: Rect::from_min_size(from, vec2(CAP_WIDTH, CAP)),
            at: pos2(bar.left(), y),
        };

        // The track in tiles of its picture, the last one cut short.
        let tiles = std::iter::successors(Some(start), |y| Some(y + TRACK_TALL))
            .take_while(|y| *y < end - 1e-3)
            .map(|y| Cut {
                part: Part::Mid,
                from: Rect::from_min_size(TRACK_FROM, vec2(TRACK_WIDTH, (end - y).min(TRACK_TALL))),
                at: pos2(bar.left() + TRACK_AT, y),
            });

        capped
            .then(|| cap(Part::Top, TOP_FROM, top))
            .into_iter()
            .chain(tiles)
            .chain(capped.then(|| cap(Part::Bottom, BOTTOM_FROM, bottom - CAP)))
            .collect()
    } else {
        Vec::new()
    }
}

/// A scroll bar: its rectangle and its arrows' and thumb's sizes, in the
/// caller's pixels.
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    pub rect: Rect,
    pub arrow: Vec2,
    pub thumb: Vec2,
}

impl Bar {
    /// The up arrow, at the bar's top.
    #[must_use]
    pub fn up(&self) -> Rect {
        Rect::from_min_size(self.rect.min, self.arrow)
    }

    /// The down arrow, at the bar's bottom.
    #[must_use]
    pub fn down(&self) -> Rect {
        let top = self.rect.bottom() - self.arrow.y;

        Rect::from_min_size(pos2(self.rect.left(), top), self.arrow)
    }

    /// How far the thumb's top runs. **Inferred**: the bar less its
    /// arrows and the thumb.
    #[must_use]
    pub fn track(&self) -> f32 {
        self.rect.height() - 2.0 * self.arrow.y - self.thumb.y
    }

    /// The thumb, scrolled `by` of `most`: under the up arrow at the top
    /// (**Game**: `ui_full.png`), as far down the track as the text is
    /// scrolled; centred on the arrows (**Inferred**).
    #[must_use]
    pub fn thumb(&self, by: f32, most: f32) -> Rect {
        let share = if most > 0.0 {
            (by / most).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let left = self.rect.left() + (self.arrow.x - self.thumb.x) / 2.0;
        let top = self.rect.top() + self.arrow.y + share * self.track();

        Rect::from_min_size(pos2(left, top), self.thumb)
    }

    /// The scroll a thumb dragged `dy` moves, of `most`: as far through
    /// the text as through the track.
    #[must_use]
    pub fn dragged(&self, dy: f32, most: f32) -> f32 {
        dy * most / self.track().max(1.0)
    }
}

/// One pass of scroll bar `bar` over a text scrolled `by` of `most`, on
/// the caller's canvas `c`, `scale` window pixels a bar pixel: each
/// arrow made by `press` and drawn by `draw` (set past the bar's, slot),
/// [`PRESSED`] while held, a click a `step`; the thumb made by `grab`.
/// How far they move the text. Over a text that fits (`most` 0), nothing
/// is drawn and no arrow or thumb takes a click (**Game**: see
/// `docs/formats/panels.md`, scroll bars).
pub fn pass<C>(
    c: &mut C,
    (bar, scale): (&Bar, f32),
    (by, most, step): (f32, f32, f32),
    press: impl Fn(&mut C, Rect, i32) -> Response,
    grab: impl Fn(&mut C, Rect) -> Response,
    draw: impl Fn(&mut C, i32, usize, Pos2),
) -> f32 {
    if most <= 0.0 {
        return 0.0;
    }

    let mut moved = 0.0;

    for (rect, past, sign) in [(bar.up(), 0, -1.0), (bar.down(), DOWN, 1.0)] {
        let response = press(c, rect, past);
        let slot = if response.is_pointer_button_down_on() {
            PRESSED
        } else {
            0
        };

        draw(c, past, slot, rect.min);

        if response.clicked() {
            moved += sign * step;
        }
    }

    // The thumb, dragged, moves the text as far through its own length
    // as it moves through the track.
    let at = bar.thumb(by, most);
    let response = grab(c, at);

    draw(c, THUMB, 0, at.min);

    if response.dragged() {
        moved += bar.dragged(response.drag_delta().y / scale, most);
    }

    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `AP03`'s bar 5001 at (174, 28), 25 × 186, `INDj`'s 17-tall arrows
    /// and 10-tall thumb.
    fn panel_bar() -> Bar {
        Bar {
            rect: Rect::from_min_size(pos2(174.0, 28.0), vec2(25.0, 186.0)),
            arrow: vec2(25.0, 17.0),
            thumb: vec2(25.0, 10.0),
        }
    }

    /// `APc9`'s bar 9101, 27 × 383 at (757, 120); `INDs`' 25 × 27 arrows
    /// and 23 × 27 thumb.
    fn briefing_bar() -> Bar {
        Bar {
            rect: Rect::from_min_size(pos2(757.0, 120.0), vec2(27.0, 383.0)),
            arrow: vec2(25.0, 27.0),
            thumb: vec2(23.0, 27.0),
        }
    }

    #[test]
    fn the_thumb_runs_between_the_arrows_as_far_as_the_text_is_scrolled() {
        let bar = panel_bar();

        assert!((bar.thumb(0.0, 90.0).top() - 45.0).abs() < 1e-3);
        assert!((bar.thumb(45.0, 90.0).top() - 116.0).abs() < 1e-3);
        assert!((bar.thumb(90.0, 90.0).bottom() - (214.0 - 17.0)).abs() < 1e-3);
    }

    #[test]
    fn the_briefing_thumb_is_centred_on_the_arrows() {
        let bar = briefing_bar();
        let top = bar.thumb(0.0, 100.0);
        let bottom = bar.thumb(100.0, 100.0);

        assert_eq!(top.min, pos2(758.0, 147.0));
        assert_eq!(top.size(), vec2(23.0, 27.0));
        assert!((bottom.max.y - bar.down().top()).abs() < 1e-3);
        assert_eq!(
            bar.down(),
            Rect::from_min_size(pos2(757.0, 476.0), vec2(25.0, 27.0))
        );
    }

    #[test]
    fn a_drag_through_the_whole_track_scrolls_the_whole_text() {
        let bar = briefing_bar();

        assert!((bar.dragged(bar.track(), 80.0) - 80.0).abs() < 1e-3);
        assert!((bar.dragged(bar.track() / 4.0, 80.0) - 20.0).abs() < 1e-3);
    }

    #[test]
    fn a_text_that_fits_does_not_scroll() {
        assert!(most(300.0, 382.0).abs() < f32::EPSILON);
        assert!((most(423.0, 382.0) - 41.0).abs() < 1e-3);
    }

    /// Pass over `bar` scrolled to `most`: the pieces drawn or made to
    /// take clicks, and the moves made.
    fn passed(most: f32) -> (usize, f32) {
        use bevy_egui::egui::{Context, Sense};
        use std::cell::Cell;

        let bar = panel_bar();
        let drawn = Cell::new(0);
        let mut moved = 0.0;

        let mut output = Context::default().run_ui(bevy_egui::egui::RawInput::default(), |ui| {
            moved = pass(
                ui,
                (&bar, 1.0),
                (0.0, most, 10.0),
                |ui, r, past| {
                    drawn.set(drawn.get() + 1);
                    ui.interact(r, ui.id().with(("a", past)), Sense::click())
                },
                |ui, r| {
                    drawn.set(drawn.get() + 1);
                    ui.interact(r, ui.id().with("t"), Sense::drag())
                },
                |_, _, _, _| drawn.set(drawn.get() + 1),
            );
        });

        output.textures_delta.clear();

        (drawn.get(), moved)
    }

    #[test]
    fn a_bar_over_text_that_fits_draws_nothing() {
        assert_eq!(passed(most(186.0, 186.0)), (0, 0.0));
        assert_eq!(passed(0.0), (0, 0.0));
    }

    #[test]
    fn a_bar_over_text_that_overflows_draws_arrows_and_thumb() {
        assert_eq!(passed(most(187.0, 186.0)).0, 3 + 3);
    }

    /// The cuts' vertical extents, top to bottom.
    fn spans(cuts: &[Cut]) -> Vec<(Part, f32, f32)> {
        cuts.iter()
            .map(|c| (c.part, c.at.y, c.at.y + c.from.height()))
            .collect()
    }

    #[test]
    fn a_rail_is_drawn_only_while_the_bar_shows() {
        let bar = panel_bar().rect;

        assert_eq!(rail(bar, 0.0), []);
        assert_eq!(rail(bar, most(186.0, 186.0)), []);
        assert_ne!(rail(bar, most(187.0, 186.0)), []);
    }

    #[test]
    fn a_rail_has_the_ends_whole_and_the_track_between_them() {
        let bar = Rect::from_min_size(pos2(100.0, 50.0), vec2(25.0, 132.0));
        let cuts = rail(bar, 40.0);
        let spans = spans(&cuts);

        assert_eq!(cuts[0].part, Part::Top);
        assert_eq!(cuts[cuts.len() - 1].part, Part::Bottom);
        assert_eq!(spans[0].1, bar.top() + CAP_IN);
        assert!((spans[spans.len() - 1].2 - (bar.bottom() - CAP_IN)).abs() < 1e-3);

        // Each piece starts where the one over it ends.
        for pair in spans.windows(2) {
            assert!((pair[0].2 - pair[1].1).abs() < 1e-3, "{spans:?}");
        }
    }

    #[test]
    fn no_piece_of_a_rail_is_stretched_whatever_the_bar() {
        for tall in [60.0, 84.0, 90.0, 132.0, 225.0, 383.0, 900.0] {
            let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(25.0, tall));
            let cuts = rail(bar, 1.0);

            assert!(!cuts.is_empty(), "{tall}");

            for cut in &cuts {
                // Cut from its picture and placed as it is: a piece
                // is drawn at its own size, so it is never scaled.
                assert!(cut.at.y >= bar.top() - 1e-3, "{tall}: {cut:?}");
                assert!(
                    cut.at.y + cut.from.height() <= bar.bottom() + 1e-3,
                    "{tall}: {cut:?}"
                );
                assert!(cut.from.height() <= TRACK_TALL, "{tall}: {cut:?}");
            }

            // The pieces cover the bar's track without a gap.
            let spans = spans(&cuts);
            let ends = spans.iter().map(|s| s.2).fold(0.0, f32::max);
            let starts = spans.iter().map(|s| s.1).fold(f32::MAX, f32::min);

            assert!(starts <= bar.top() + CAP_IN + 1e-3, "{tall}");
            assert!(ends >= bar.bottom() - CAP_IN - 1e-3, "{tall}");
        }
    }

    #[test]
    fn a_bar_too_short_for_both_ends_is_a_track_alone() {
        let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(25.0, 70.0));
        let cuts = rail(bar, 1.0);

        assert_ne!(cuts, []);
        assert!(cuts.iter().all(|c| c.part == Part::Mid), "{cuts:?}");
    }
}
