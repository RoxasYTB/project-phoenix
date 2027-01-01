pub const VIDEO_MAX_W: f32 = 1900.;
pub const FOOTER_H: f32 = 80.;
pub const PORTRAIT_FOOTER_H: f32 = 142.;
pub const FOOTER_PAD_X: f32 = 20.;
pub const RING: f32 = 48.;

pub fn video_size(viewport_w: f32, viewport_h: f32, portrait: bool) -> (f32, f32) {
    if portrait {
        let h = (viewport_h - 160.).max(240.);
        let w = ((h + 2. - PORTRAIT_FOOTER_H) * 9. / 16.).ceil().min((viewport_w - 160.).max(375.)).max(375.);
        (w, h)
    } else {
        let w = (viewport_w - 110.).min((viewport_h - 310.) * 16. / 9.).min(VIDEO_MAX_W).ceil().max(500.);
        (w, ((w - 2.) * 9. / 16.).round() + FOOTER_H + 2.)
    }
}

pub const SAMPLE_SECS: f64 = 0.25;
pub const SEND_EVERY: f64 = 5.;
pub const MAX_FAILURES: u8 = 3;
pub const MAX_LEAD: f64 = 1.;

pub fn video_key(id: u64) -> gpui::SharedString {
    format!("quest:{id}").into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Play {
    Playing,
    Paused,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub state: Play,
    pub position: f64,
    pub rate: f64,
    pub seeks: u32,
}

#[derive(Debug)]
pub struct Watch {
    target: f64,
    reached: f64,
    finished: bool,
    last: Option<Sample>,
    sent: f64,
    accepted: f64,
    in_flight: bool,
    failures: u8,
    retry: f64,
    lead: f64,
    interrupted: bool,
}

impl Watch {
    pub fn new(target: f64, start: f64) -> Self {
        Self { target, reached: start, finished: false, last: None, sent: start, accepted: start, in_flight: false, failures: 0, retry: 0., lead: 0., interrupted: false }
    }

    pub fn sample(&mut self, now: Sample, elapsed: f64) -> bool {
        self.retry = (self.retry - elapsed).max(0.);
        let Some(prev) = self.last.replace(now) else {
            self.interrupted |= now.position > self.reached + 0.05;
            return false;
        };
        if prev.state == Play::Ended {
            return false;
        }
        let advance = now.position - prev.position;
        let continuous = (prev.rate - 1.).abs() < 1e-9
            && (now.rate - 1.).abs() < 1e-9
            && prev.seeks == now.seeks
            && prev.position <= self.reached + 0.05
            && advance >= 0.;
        let lead = (self.lead + advance - elapsed).max(0.);
        if continuous && lead <= MAX_LEAD {
            self.lead = lead;
            self.reached = self.reached.max(now.position);
            self.finished |= now.state == Play::Ended;
        }
        prev.state == Play::Playing && now.state != Play::Playing
    }

    pub fn hidden(&mut self, elapsed: f64) {
        self.retry = (self.retry - elapsed).max(0.);
        self.interrupted |= self.last.take().is_some();
    }

    pub fn resume_at(&mut self, position: f64, seeks: u32) -> Option<f64> {
        let at = (std::mem::take(&mut self.interrupted) && position > self.reached + 0.05).then_some(self.reached)?;
        self.last = Some(Sample { state: Play::Playing, position: at, rate: 1., seeks: seeks + 1 });
        Some(at)
    }

    pub fn value(&self) -> f64 {
        if self.finished && self.target - self.reached < 1. { self.target } else { self.reached.min(self.target) }
    }

    pub fn next_report(&mut self, open_quest: bool, flush: bool) -> Option<f64> {
        let value = self.value();
        if !open_quest || self.in_flight || self.failures >= MAX_FAILURES || value <= self.sent {
            return None;
        }
        if !flush && (self.retry > 0. || value < self.target && value - self.sent < SEND_EVERY) {
            return None;
        }
        self.sent = value;
        self.in_flight = true;
        Some(value)
    }

    pub fn reported(&mut self, ok: bool) -> bool {
        self.in_flight = false;
        if ok {
            self.accepted = self.sent;
            self.failures = 0;
        } else {
            self.sent = self.accepted;
            self.failures += 1;
            self.retry = SEND_EVERY;
        }
        !ok && self.failures == MAX_FAILURES
    }

    pub fn idle(&self) -> bool {
        !self.in_flight
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(position: f64) -> Sample {
        Sample { state: Play::Playing, position, rate: 1., seeks: 0 }
    }

    fn play(w: &mut Watch, from: f64, to: f64) {
        let steps = ((to - from) / SAMPLE_SECS).round() as usize;
        for i in 0..=steps {
            w.sample(playing(from + i as f64 * SAMPLE_SECS), SAMPLE_SECS);
        }
    }

    #[test]
    fn a_full_natural_play_reaches_the_target() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 32.75);
        assert!(w.sample(Sample { state: Play::Ended, position: 32.9, rate: 1., seeks: 0 }, SAMPLE_SECS));
        assert_eq!(w.value(), 33.);
    }

    #[test]
    fn pause_seek_replay_and_speed_do_not_count() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 4.);
        assert!(w.sample(Sample { state: Play::Paused, position: 4., rate: 1., seeks: 0 }, SAMPLE_SECS));
        w.sample(Sample { state: Play::Paused, position: 4., rate: 1., seeks: 0 }, 30.);
        assert_eq!(w.value(), 4.);
        play(&mut w, 20., 24.);
        assert_eq!(w.value(), 4.);
        play(&mut w, 1., 3.);
        assert_eq!(w.value(), 4.);
        for i in 0..20 {
            w.sample(Sample { state: Play::Playing, position: 4. + i as f64 * 0.5, rate: 2., seeks: 0 }, SAMPLE_SECS);
        }
        assert_eq!(w.value(), 4.);
        play(&mut w, 13.5, 15.);
        assert_eq!(w.value(), 4.);
        play(&mut w, 4., 6.);
        assert_eq!(w.value(), 6.);
    }

    #[test]
    fn counting_goes_on_after_a_pause_between_two_samples() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 4.);
        w.sample(Sample { state: Play::Paused, position: 4.2, rate: 1., seeks: 0 }, SAMPLE_SECS);
        w.sample(playing(4.35), SAMPLE_SECS);
        play(&mut w, 4.6, 8.1);
        assert_eq!(w.value(), 8.1);
    }

    #[test]
    fn audio_blocks_longer_than_the_sampling_step_still_count() {
        let mut w = Watch::new(33., 0.);
        w.sample(playing(0.), SAMPLE_SECS);
        for i in 1..=40 {
            w.sample(playing((i / 3) as f64 * 0.75 + 0.75), SAMPLE_SECS);
        }
        assert_eq!(w.value(), 10.5);
        w.sample(Sample { state: Play::Paused, position: 10.5, rate: 1., seeks: 0 }, SAMPLE_SECS);
        w.sample(Sample { state: Play::Paused, position: 11., rate: 1., seeks: 0 }, SAMPLE_SECS);
        play(&mut w, 11., 13.);
        assert_eq!(w.value(), 13.);
    }

    #[test]
    fn small_seeks_and_runaway_positions_do_not_count() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 2.);
        w.sample(Sample { state: Play::Playing, position: 2.75, rate: 1., seeks: 1 }, SAMPLE_SECS);
        assert_eq!(w.value(), 2.);
        let mut w = Watch::new(33., 0.);
        for i in 0..20 {
            w.sample(playing(i as f64 * 0.75), SAMPLE_SECS);
        }
        assert!(w.value() <= 20. * SAMPLE_SECS + MAX_LEAD);
    }

    #[test]
    fn a_slow_drag_of_the_bar_counts_nothing() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 2.);
        for i in 0..=20 {
            w.sample(Sample { state: Play::Paused, position: 2. + f64::from(i) * 0.2, rate: 1., seeks: 1 + i }, SAMPLE_SECS);
        }
        assert_eq!(w.value(), 2.);
    }

    #[test]
    fn a_hidden_picture_counts_nothing_and_rewinds() {
        let mut w = Watch::new(33., 0.);
        w.hidden(SAMPLE_SECS);
        assert_eq!(w.resume_at(0.2, 0), None);
        play(&mut w, 0., 2.);
        w.hidden(SAMPLE_SECS);
        assert_eq!(w.resume_at(2.3, 0), Some(2.));
        assert_eq!(w.resume_at(2.3, 0), None);
        w.sample(playing(2.3), SAMPLE_SECS);
        assert_eq!(w.value(), 2.);
    }

    #[test]
    fn a_first_sample_after_the_start_rewinds_and_credits_nothing_before_it() {
        let mut w = Watch::new(33., 0.);
        w.hidden(SAMPLE_SECS);
        w.sample(playing(0.2), SAMPLE_SECS);
        assert_eq!(w.value(), 0.);
        assert_eq!(w.resume_at(0.45, 0), Some(0.));
        for i in 1..=8 {
            w.sample(Sample { seeks: 1, ..playing(f64::from(i) * SAMPLE_SECS) }, SAMPLE_SECS);
        }
        assert_eq!(w.value(), 2.);
    }

    #[test]
    fn a_late_first_sample_rewinds_then_slow_frames_reach_the_target() {
        let mut w = Watch::new(33., 0.);
        w.sample(playing(3.), 3.);
        assert_eq!(w.value(), 0.);
        assert_eq!(w.resume_at(3., 0), Some(0.));
        for i in 1..=11 {
            w.sample(Sample { seeks: 1, ..playing(f64::from(i) * 3.) }, 3.);
        }
        assert_eq!(w.value(), 33.);
    }

    #[test]
    fn jumps_speed_and_hidden_time_after_the_start_count_nothing() {
        let mut w = Watch::new(33., 0.);
        w.sample(playing(0.), SAMPLE_SECS);
        w.sample(playing(3.), SAMPLE_SECS);
        assert_eq!(w.value(), 0.);
        w.sample(Sample { rate: 2., ..playing(3.5) }, 3.);
        w.sample(Sample { seeks: 1, ..playing(20.) }, 3.);
        w.hidden(3.);
        w.sample(playing(23.), 3.);
        assert_eq!(w.value(), 0.);
        let mut w = Watch::new(33., 0.);
        w.sample(Sample { seeks: 1, ..playing(0.3) }, SAMPLE_SECS);
        assert_eq!(w.value(), 0.);
    }

    #[test]
    fn a_failed_report_is_sent_again() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 32.75);
        assert!(w.next_report(true, false).is_some());
        w.reported(true);
        w.sample(Sample { state: Play::Ended, position: 33., rate: 1., seeks: 0 }, SAMPLE_SECS);
        assert_eq!(w.next_report(true, true), Some(33.));
        w.reported(false);
        assert_eq!(w.next_report(true, false), None, "waits before retrying");
        assert_eq!(w.next_report(true, true), Some(33.), "closing retries at once");
        w.reported(false);
        for _ in 0..20 {
            w.sample(Sample { state: Play::Ended, position: 33., rate: 1., seeks: 0 }, SAMPLE_SECS);
        }
        assert_eq!(w.next_report(true, false), Some(33.));
    }

    #[test]
    fn seeking_to_the_end_is_not_a_finish() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 2.);
        w.sample(Sample { state: Play::Ended, position: 33., rate: 1., seeks: 0 }, SAMPLE_SECS);
        assert_eq!(w.value(), 2.);
    }

    #[test]
    fn reports_every_five_seconds_then_once_on_close() {
        let mut w = Watch::new(33., 0.);
        play(&mut w, 0., 4.75);
        assert_eq!(w.next_report(true, false), None);
        play(&mut w, 4.75, 5.);
        assert_eq!(w.next_report(true, false), Some(5.));
        play(&mut w, 5., 11.);
        assert_eq!(w.next_report(true, false), None, "one report in flight");
        assert!(!w.reported(true));
        assert_eq!(w.next_report(true, true), Some(11.));
        w.reported(true);
        assert_eq!(w.next_report(true, true), None);
    }

    #[test]
    fn nothing_is_reported_without_playback_or_enrollment() {
        let mut w = Watch::new(33., 10.);
        for _ in 0..100 {
            w.sample(Sample { state: Play::Paused, position: 10., rate: 1., seeks: 0 }, SAMPLE_SECS);
        }
        assert_eq!(w.next_report(true, true), None);
        play(&mut w, 10., 20.);
        assert_eq!(w.next_report(false, true), None);
    }

    #[test]
    fn three_failures_stop_the_reports() {
        let mut w = Watch::new(60., 0.);
        for (i, gave_up) in [false, false, true].into_iter().enumerate() {
            play(&mut w, i as f64 * 6., (i + 1) as f64 * 6.);
            assert!(w.next_report(true, false).is_some());
            assert_eq!(w.reported(false), gave_up);
        }
        play(&mut w, 18., 30.);
        assert_eq!(w.next_report(true, true), None);
    }

    #[test]
    fn video_fits_the_window_and_keeps_its_ratio() {
        assert_eq!(video_size(1600., 1000., false), (1227., 771.));
        assert_eq!(video_size(800., 700., false), (690., 469.));
        assert_eq!(video_size(400., 700., false).0, 500.);
        let (w, h) = video_size(1600., 1000., true);
        assert_eq!((w, h), (394., 840.));
    }
}
