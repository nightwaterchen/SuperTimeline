//! The hours down the side of the day board. The whole day fits the page; the hours around
//! the pointer open up and the others give way evenly, as the days of the week and month do.
use super::*;
use std::f32::consts::PI;

const STEPS: usize = 96;
const DAY: f32 = 1440.;
/// How tall an hour opens under the pointer, and how many minutes to either side open with it.
const OPEN: f32 = 72.;
const REACH: f32 = 150.;
/// How far the minute under the pointer may stray from where it lies in a plain day. Within
/// this, small moves leave the page still, so that a button can be aimed at.
const STRAY: f32 = 75.;

/// Where every quarter of an hour lies on the page.
#[derive(Clone, Copy)]
pub(super) struct Clock {
    top: f32,
    at: [f32; STEPS + 1],
}

impl Clock {
    fn plain(tall: f32) -> Self {
        Self {
            top: 0.,
            at: std::array::from_fn(|i| tall * i as f32 / STEPS as f32),
        }
    }

    /// The day with the hours around `lens` opened, which stays at `y`.
    fn opened(tall: f32, lens: f32, y: f32) -> Self {
        let more = (OPEN - tall / 24.).max(0.) / 60.;
        // How much the opening adds up to a distance from the lens, before it is fitted in.
        let extra = |d: f32| {
            let d = d.min(REACH);
            more * (d / 2. + REACH / (2. * PI) * (PI * d / REACH).sin())
        };
        let side = |span: f32, room: f32| {
            // Near an end of the day it opens less, or the last hours would run into each other.
            let share = (0.45 * room / extra(span).max(0.01)).min(1.);
            (share, (room - share * extra(span)) / span.max(0.01))
        };
        let (up, down) = (side(lens, y), side(DAY - lens, tall - y));
        let at = std::array::from_fn(|i| {
            let off = DAY * i as f32 / STEPS as f32 - lens;
            let (share, rest) = if off < 0. { up } else { down };
            y + off.signum() * (rest * off.abs() + share * extra(off.abs()))
        });
        Self { top: 0., at }
    }

    /// Runs on evenly past both ends of the day.
    pub fn y(&self, minute: f32) -> f32 {
        let i =
            ((minute * STEPS as f32 / DAY).floor() as isize).clamp(0, STEPS as isize - 1) as usize;
        let part = minute * STEPS as f32 / DAY - i as f32;
        self.top + self.at[i] + (self.at[i + 1] - self.at[i]) * part
    }

    pub fn minute(&self, y: f32) -> f32 {
        let y = y - self.top;
        let i = self.at.partition_point(|a| *a <= y).clamp(1, STEPS) - 1;
        (i as f32 + (y - self.at[i]) / (self.at[i + 1] - self.at[i])) * DAY / STEPS as f32
    }

    /// Where `y` comes to lie `minutes` later.
    pub fn later(&self, y: f32, minutes: i64) -> f32 {
        self.y(self.minute(y) + minutes as f32)
    }
}

/// The opening on its way to where the pointer is.
#[derive(Default)]
pub(super) struct Lens {
    now: Option<Clock>,
    tall: f32,
    /// The pointer it was last set for, and the minute it opened around.
    at: Option<(f32, f32)>,
    /// Something was held a moment ago: it stays where it was let go.
    held: bool,
}

impl Lens {
    /// The hours for this frame, with the pointer at `over`. While something is held the
    /// page keeps still.
    pub fn follow(
        &mut self,
        ui: &Ui,
        top: f32,
        tall: f32,
        over: Option<f32>,
        held: bool,
        reduced: bool,
    ) -> Clock {
        let plain = Clock::plain(tall);
        let mut now = self.now.filter(|_| self.tall == tall).unwrap_or(plain);
        self.tall = tall;
        if !held {
            let goal = match over {
                Some(y) => {
                    let y = (y - top).clamp(0., tall);
                    let (y, lens) = self
                        .at
                        .filter(|(at, _)| (at - y).abs() < 0.5)
                        .unwrap_or_else(|| {
                            let here = plain.minute(y);
                            let stray = if self.held { DAY } else { STRAY };
                            (
                                y,
                                now.minute(y)
                                    .clamp(here - stray, here + stray)
                                    .clamp(0., DAY),
                            )
                        });
                    self.at = Some((y, lens));
                    Clock::opened(tall, lens, y)
                }
                None => {
                    self.at = None;
                    plain
                }
            };
            let part = if reduced {
                1.
            } else {
                1. - (-14. * ui.input(|i| i.stable_dt).min(0.05)).exp()
            };
            let mut far = 0_f32;
            for (now, goal) in now.at.iter_mut().zip(goal.at) {
                far = far.max((goal - *now).abs());
                *now += (goal - *now) * part;
            }
            if far > 0.1 && !reduced {
                ui.ctx().request_repaint();
            } else {
                now = goal;
            }
        }
        self.held = held;
        self.now = Some(now);
        Clock { top, ..now }
    }
}
