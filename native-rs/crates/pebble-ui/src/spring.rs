// The island's motion (app/renderer/island/spring.ts): one spring per dimension (width, height, radius). A new target
// steers the running spring and never restarts it, so opening while it closes carries on smoothly instead of jumping.
// Growing: response 0.42 s, damping 0.86 (a hint of overshoot). Shrinking: 0.34 s, damping 1 (settles without wobble).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
}

impl Spring {
    pub fn new(v: f32) -> Self { Spring { value: v, target: v, velocity: 0.0 } }

    /// Semi-implicit Euler in 240 Hz substeps (stable at any frame rate).
    pub fn step(&mut self, dt: f32, response: f32, damping: f32) {
        let stiffness = (2.0 * std::f32::consts::PI / response).powi(2);
        let friction = 4.0 * std::f32::consts::PI * damping / response;
        let steps = (dt * 240.0).ceil().max(1.0) as usize;
        let h = dt / steps as f32;
        for _ in 0..steps {
            self.velocity += (-stiffness * (self.value - self.target) - friction * self.velocity) * h;
            self.value += self.velocity * h;
        }
        if self.settled() { self.value = self.target; self.velocity = 0.0; }
    }

    pub fn settled(&self) -> bool { (self.value - self.target).abs() < 0.25 && self.velocity.abs() < 0.5 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub w: f32, pub h: f32, pub r: f32 }

pub struct RectSpring {
    pub w: Spring,
    pub h: Spring,
    pub r: Spring,
    /// where the current move started (for content fading, see `progress`)
    pub from: Rect,
}

impl RectSpring {
    pub fn new(start: Rect) -> Self { RectSpring { w: Spring::new(start.w), h: Spring::new(start.h), r: Spring::new(start.r), from: start } }
    pub fn value(&self) -> Rect { Rect { w: self.w.value, h: self.h.value, r: self.r.value } }
    pub fn target(&self) -> Rect { Rect { w: self.w.target, h: self.h.target, r: self.r.target } }
    pub fn settled(&self) -> bool { self.w.settled() && self.h.settled() && self.r.settled() }

    pub fn set_target(&mut self, t: Rect) {
        if self.target() == t { return }
        self.from = self.value();
        (self.w.target, self.h.target, self.r.target) = (t.w, t.h, t.r);
    }

    /// Jump without animation (reduced motion, first frame).
    pub fn snap(&mut self, t: Rect) { *self = RectSpring::new(t) }

    /// speed > 1 is faster (Settings → animation speed).
    pub fn step(&mut self, dt: f32, speed: f32) {
        // decided by the whole move, not where it is now: once past the target it would flip mid-move.
        // 0.75 gives a visible hint of overshoot (about 2-3%) when opening; shrinking settles without one.
        let growing = self.h.target > self.from.h || self.w.target > self.from.w;
        let response = if growing { 0.42 } else { 0.34 } / speed;
        let damping = if growing { 0.75 } else { 1.0 };
        self.w.step(dt, response, damping);
        self.h.step(dt, response, damping);
        self.r.step(dt, response, 1.0);
    }

    /// 0 at the start of the current move, 1 at its target (by the slower of width and height).
    pub fn progress(&self) -> f32 {
        let p = |cur: f32, from: f32, to: f32| if (to - from).abs() < 0.5 { 1.0 } else { 1.0 - (to - cur).abs() / (to - from).abs() };
        p(self.w.value, self.from.w, self.w.target).min(p(self.h.value, self.from.h, self.h.target)).clamp(0.0, 1.0)
    }
}

/// Jelly: a kick adds a fading wobble on top of the spring; the squash amount t seconds after the kick.
pub fn jelly(t: f32, amp: f32) -> f32 {
    if !(0.0..=1.2).contains(&t) { return 0.0 }
    amp * (-t / 0.22).exp() * (2.0 * std::f32::consts::PI * 3.2 * t).sin()
}

/// Content fades in late in a move: small content in the last 10 %, a page after 70 %.
pub fn content_opacity(progress: f32, threshold: f32) -> f32 { ((progress - threshold) / (1.0 - threshold)).clamp(0.0, 1.0) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_with_a_hint_of_overshoot_and_shrinks_without_one() {
        let mut s = RectSpring::new(Rect { w: 150.0, h: 30.0, r: 15.0 });
        s.set_target(Rect { w: 330.0, h: 34.0, r: 17.0 });
        let mut peak: f32 = 0.0;
        for _ in 0..120 { s.step(1.0 / 60.0, 1.0); peak = peak.max(s.w.value); }
        assert!(s.settled());
        assert_eq!(s.value(), Rect { w: 330.0, h: 34.0, r: 17.0 });
        assert!(peak > 330.2 && peak < 335.0, "a hint: {peak}");
        s.set_target(Rect { w: 150.0, h: 30.0, r: 15.0 });
        let mut low = f32::MAX;
        for _ in 0..120 { s.step(1.0 / 60.0, 1.0); low = low.min(s.w.value); }
        assert_eq!(s.w.value, 150.0);
        assert!(low >= 149.0, "{low}");
    }

    #[test]
    fn a_new_target_steers_the_running_spring() {
        let mut s = RectSpring::new(Rect { w: 100.0, h: 30.0, r: 15.0 });
        s.set_target(Rect { w: 500.0, h: 200.0, r: 30.0 });
        for _ in 0..6 { s.step(1.0 / 60.0, 1.0); }
        let (w, v) = (s.w.value, s.w.velocity);
        s.set_target(Rect { w: 100.0, h: 30.0, r: 15.0 });
        assert_eq!((s.w.value, s.w.velocity), (w, v), "no jump, no restart");
        assert!(s.progress() < 0.05);
    }

    #[test]
    fn jelly_fades_and_content_fades_in_late() {
        assert_eq!(jelly(-0.1, 0.06), 0.0);
        assert_eq!(jelly(1.3, 0.06), 0.0);
        assert!(jelly(0.05, 0.06) > 0.0);
        assert!(jelly(1.0, 0.06).abs() < 0.002);
        assert_eq!(content_opacity(0.5, 0.7), 0.0);
        assert!((content_opacity(0.85, 0.7) - 0.5).abs() < 1e-5);
        assert_eq!(content_opacity(1.0, 0.9), 1.0);
    }
}
