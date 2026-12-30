//! The slide when the day or the year page goes to another date. The week and month pages
//! move along their own axis instead.
use super::*;

struct Slide {
    page: Page,
    from: NaiveDate,
    start: f64,
}

/// What is on screen this frame.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub date: NaiveDate,
    /// Where the page is heading; anything that goes on from here counts from it.
    pub target: NaiveDate,
    /// How far to the side, from -1 to 1.
    pub offset: f32,
    pub opacity: f32,
}

#[derive(Default)]
pub(super) struct Turn {
    slide: Option<Slide>,
}

/// The period a date belongs to on its page.
fn period(page: Page, date: NaiveDate) -> i32 {
    if page == Page::Year {
        date.year()
    } else {
        date.num_days_from_ce()
    }
}

/// Two equal halves let a reversal retrace the frame currently on screen.
fn length(page: Page) -> f64 {
    if page == Page::Year { 0.36 } else { 0.22 }
}

impl Turn {
    /// `pull` is how far a drag already moved the page, as given to `frame`.
    pub fn navigate(
        &mut self,
        ctx: &egui::Context,
        page: Page,
        from: NaiveDate,
        to: NaiveDate,
        pull: f32,
    ) {
        let previous = self.slide.take().filter(|s| s.page == page);
        let step = period(page, to) - period(page, from);
        if step == 0 {
            return;
        }
        let now = ctx.input(|i| i.time);
        let length = length(page);
        let mut start = now;
        if let Some(old) = previous.filter(|s| now - s.start < length) {
            if period(page, old.from) == period(page, to) {
                start -= length - (now - old.start);
            } else if now - old.start < length / 2. {
                // Repeated key presses can change the destination before the old page leaves.
                self.slide = Some(old);
                return;
            }
        } else if pull * (step as f32) < 0. {
            // Go on from where the hand left the page.
            start -= f64::from(pull.abs()) * length / 2.;
        }
        self.slide = Some(Slide { page, from, start });
    }

    /// Only the visible date changes halfway through. Navigation always uses the target.
    pub fn frame(
        &mut self,
        ctx: &egui::Context,
        page: Page,
        target: NaiveDate,
        skip: bool,
        pull: f32,
    ) -> Frame {
        let rest = Frame {
            date: target,
            target,
            offset: 0.,
            opacity: 1.,
        };
        if skip || self.slide.as_ref().is_some_and(|s| s.page != page) {
            self.slide = None;
        }
        if skip {
            return rest;
        }
        let at = |date, phase: f32, side: f32| Frame {
            date,
            target,
            offset: side * egui::emath::easing::quadratic_in(phase),
            opacity: 1. - egui::emath::easing::cubic_in(phase),
        };
        let Some(slide) = &self.slide else {
            return if pull == 0. {
                rest
            } else {
                at(target, pull.abs(), pull.signum())
            };
        };
        let progress = (ctx.input(|i| i.time) - slide.start) / length(page);
        if progress >= 1. {
            self.slide = None;
            return rest;
        }
        ctx.request_repaint();
        let direction = (period(page, target) - period(page, slide.from)).signum() as f32;
        let phase = (2. * progress.min(1. - progress)) as f32;
        if progress < 0.5 {
            at(slide.from, phase, -direction)
        } else {
            at(target, phase, direction)
        }
    }
}
