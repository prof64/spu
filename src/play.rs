//! Playing animations: which tick of which animation a sprite shows as it
//! plays, the cues it reaches, and how its parts settle when it switches
//! animations. This follows the specification's section of that name.
//!
//! Played on its own, a motion shows tick 0, 1, 2 and so on. Reaching its
//! loop's `to`, it goes back to `from`, lap after lap, until it is let go.
//! Let go, it finishes the lap it is on, plays on from `to` to its last tick,
//! and ends. With no loop, it plays from 0 to its last tick and ends.
use crate::picture::{self, Frame, Placed, Placement};
use crate::sprite::{Loop, Motion, Sprite};

/// How many ticks a switch takes to settle.
pub const SETTLE: u32 = 4;

impl Motion {
    /// The tick after `tick` as the motion plays, or `None` where it ends.
    /// `let_go` says whether it has been let go.
    pub fn next_tick(&self, tick: u32, let_go: bool) -> Option<u32> {
        let next = tick.checked_add(1)?;
        match self.r#loop.filter(|l| l.from < l.to) {
            Some(Loop { from, to }) if next == to && !let_go => Some(from),
            _ => (next < self.length).then_some(next),
        }
    }

    /// The tick the motion shows after `played` ticks of play on its own, if
    /// it was let go while play tick `let_go` showed (`None`: never). `None`
    /// once it has ended. This is tick 0 followed through
    /// [`Motion::next_tick`] `played` times, worked out at once.
    pub fn tick_after(&self, played: u32, let_go: Option<u32>) -> Option<u32> {
        let (played, length) = (u64::from(played), u64::from(self.length));
        let Some(Loop { from, to }) = self.r#loop.filter(|l| l.from < l.to) else {
            return (played < length).then_some(played as u32);
        };
        let (from, to) = (u64::from(from), u64::from(to));
        let lap = to - from;
        // Never let go: the way in, then lap after lap.
        let repeating = |t: u64| if t < to { t } else { from + (t - from) % lap };
        let tick = match let_go {
            None => repeating(played),
            Some(at) => {
                // The last play tick of the lap it was on when let go. A lap
                // starts at `from`; the way in counts as part of the first.
                let last = from + (u64::from(at).saturating_sub(from) / lap + 1) * lap - 1;
                if played <= last { repeating(played) } else { to + (played - last - 1) }
            }
        };
        (tick < length).then_some(tick as u32)
    }

    /// The names of the cues at `tick`.
    pub fn cues_at(&self, tick: u32) -> impl Iterator<Item = &str> {
        self.cues.iter().filter(move |c| c.tick == tick).map(|c| c.name.as_str())
    }
}

/// Where a part settling from `old` to `new` is drawn on tick `t` (0 to 3)
/// after a switch: each number goes (t + 1)/4 of the way, as
/// `new + (old − new) × (3 − t)/4`. The old rotation first moves by whole
/// turns to within half a turn of the new one (exactly half a turn above it
/// counts, below it does not), so the part turns the shorter way.
pub fn settle(old: Placement, new: Placement, t: u32) -> Placement {
    let rest = f64::from(SETTLE - 1 - t.min(SETTLE - 1)) / f64::from(SETTLE);
    let mix = |a: f64, b: f64| b + (a - b) * rest;
    let turn = new.rotation - old.rotation;
    let near = new.rotation - (turn - 360.0 * ((turn + 180.0) / 360.0).floor());
    Placement { x: mix(old.x, new.x), y: mix(old.y, new.y), rotation: mix(near, new.rotation), scale_x: mix(old.scale_x, new.scale_x), scale_y: mix(old.scale_y, new.scale_y) }
}

/// A sprite playing in one view, by the specification's rules. It shows the
/// base until an animation is requested. From the base, a request starts at
/// the next tick; from any other animation, the one playing is let go and
/// the request waits for it to end. A cut starts its animation at the next
/// tick, whatever plays. At every switch the parts settle into the new
/// animation over its first [`SETTLE`] ticks.
///
/// Each tick, a game draws what [`Player::placed`] gives (or
/// [`Player::picture`]), then calls [`Player::advance`], which returns the
/// cues of the tick just shown and moves on. Requests and cuts count from
/// the next tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// The view it plays. Each view keeps its own lengths and loops.
    pub view: usize,
    /// The animation that plays whenever nothing else does: the first.
    pub base: usize,
    /// The animation playing.
    pub current: usize,
    /// The tick of `current` that shows.
    pub tick: u32,
    /// Whether `current` has been let go.
    pub let_go: bool,
    /// The animation asked for. From the base it starts at the next tick;
    /// from any other animation, when that one ends.
    pub waiting: Option<usize>,
    /// Whether `waiting` was asked for by a cut, so it starts at the next
    /// tick whatever plays.
    pub cutting: bool,
    /// Set at a switch, while the parts settle.
    pub settle: Option<Settle>,
}

/// Parts settling after a switch.
#[derive(Clone, Debug, PartialEq)]
pub struct Settle {
    /// Where each part in the view's list was drawn on the last tick before
    /// the switch; `None` where it was not drawn.
    pub from: Vec<Option<Placement>>,
    /// Ticks played since the switch: 0 to 3.
    pub tick: u32,
}

impl Player {
    /// The base, playing from its tick 0.
    pub fn new(view: usize) -> Self {
        Self { view, base: 0, current: 0, tick: 0, let_go: false, waiting: None, cutting: false, settle: None }
    }

    /// Ask for `animation`. From the base, it starts at the next tick. From
    /// any other animation, the one playing is let go and `animation` starts
    /// when it ends. A later request takes the place of one still waiting.
    pub fn request(&mut self, animation: usize) {
        self.let_go |= self.current != self.base;
        self.waiting = Some(animation);
    }

    /// Start `animation` at the next tick, whatever plays: an interruption,
    /// which a game may choose instead of a request.
    pub fn cut(&mut self, animation: usize) {
        self.waiting = Some(animation);
        self.cutting = true;
    }

    /// One tick of play. Returns the names of the cues at the tick just
    /// shown, then moves on: to the next tick or, at a switch, to tick 0 of
    /// the animation that follows.
    pub fn advance<'a>(&mut self, sprite: &'a Sprite) -> Vec<&'a str> {
        let motion = motion(sprite, self.current, self.view);
        let cues = motion.map_or_else(Vec::new, |m| m.cues_at(self.tick).collect());
        // From the base a request starts at once, and a cut does from anything.
        if (self.cutting || self.current == self.base)
            && let Some(next) = self.waiting.take()
        {
            self.switch(sprite, next);
            return cues;
        }
        match motion.and_then(|m| m.next_tick(self.tick, self.let_go)) {
            Some(tick) => {
                self.tick = tick;
                self.settle = self.settle.take().map(|s| Settle { tick: s.tick + 1, ..s }).filter(|s| s.tick < SETTLE);
            }
            // A base with no motion in this view has nothing to play or end.
            None if motion.is_none() && self.current == self.base => {}
            None => {
                let next = self.waiting.take().unwrap_or(self.base);
                self.switch(sprite, next);
            }
        }
        cues
    }

    /// Where each part in the view's list is drawn now, settling included,
    /// whatever the looks; `None` where it is not drawn.
    pub fn placements(&self, sprite: &Sprite) -> Vec<Option<Placement>> {
        let Some(v) = sprite.views.get(self.view) else { return Vec::new() };
        let mut list = match motion(sprite, self.current, self.view) {
            Some(_) => picture::placements(sprite, self.view, self.current, f64::from(self.tick)),
            None => vec![None; v.parts.len()],
        };
        if let Some(s) = &self.settle {
            for (p, old) in list.iter_mut().zip(&s.from) {
                if let (Some(p), Some(old)) = (p.as_mut(), old) {
                    *p = settle(*old, *p, s.tick);
                }
            }
        }
        list
    }

    /// What the view draws now, back to front, with `variants` active: what
    /// [`picture::placed`] gives for `current` at `tick`, with every part
    /// drawn before the switch moved to where it settles.
    pub fn placed(&self, sprite: &Sprite, variants: &[usize]) -> Vec<Placed> {
        if motion(sprite, self.current, self.view).is_none() {
            return Vec::new();
        }
        let mut list = picture::placed(sprite, self.view, self.current, f64::from(self.tick), variants);
        if let Some(s) = &self.settle {
            for p in &mut list {
                if let Some(Some(old)) = s.from.get(p.part) {
                    p.placement = settle(*old, p.placement, s.tick);
                    p.matrix = p.placement.matrix();
                }
            }
        }
        list
    }

    /// The picture the view shows now: painted as the reference picture is,
    /// from [`Player::placed`].
    pub fn picture(&self, sprite: &Sprite, variants: &[usize]) -> Frame {
        picture::paint(sprite, self.view, &self.placed(sprite, variants), variants)
    }

    /// Switch to `animation` at its tick 0, settling from where the parts
    /// were drawn. An animation with no motion in this view ends as soon as
    /// it starts.
    fn switch(&mut self, sprite: &Sprite, mut animation: usize) {
        let from = self.placements(sprite);
        while animation != self.base && motion(sprite, animation, self.view).is_none() {
            animation = self.waiting.take().unwrap_or(self.base);
        }
        *self = Self { current: animation, settle: Some(Settle { from, tick: 0 }), base: self.base, ..Self::new(self.view) };
    }
}

fn motion(sprite: &Sprite, animation: usize, view: usize) -> Option<&Motion> {
    sprite.animations.get(animation)?.views.get(view)?.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::{Animation, Cue, Key, ROTATION, Track, View, ViewPart, X};

    fn motion(length: u32, r#loop: Option<(u32, u32)>) -> Motion {
        Motion { length, r#loop: r#loop.map(|(from, to)| Loop { from, to }), ..Motion::default() }
    }
    fn cued(mut m: Motion, cues: &[(u32, &str)]) -> Motion {
        m.cues = cues.iter().map(|&(tick, name)| Cue { tick, name: name.into() }).collect();
        m
    }
    /// What a motion played on its own shows, tick by tick, until it ends or
    /// for `ticks` ticks.
    fn played(m: &Motion, let_go: Option<u32>, ticks: u32) -> Vec<u32> {
        (0..ticks).map_while(|t| m.tick_after(t, let_go)).collect()
    }

    #[test]
    fn a_motion_with_no_loop_plays_once() {
        let attack = motion(4, None);
        assert_eq!(played(&attack, None, 10), [0, 1, 2, 3]);
        assert_eq!(played(&attack, Some(1), 10), [0, 1, 2, 3]);
    }

    #[test]
    fn a_loop_repeats_until_let_go_then_the_motion_finishes_its_lap_and_plays_its_way_out() {
        // Falling asleep (0, 1), breathing (2, 3, 4), waking up (5, 6).
        let sleep = motion(7, Some((2, 5)));
        assert_eq!(played(&sleep, None, 12), [0, 1, 2, 3, 4, 2, 3, 4, 2, 3, 4, 2]);
        assert_eq!(played(&sleep, Some(6), 20), [0, 1, 2, 3, 4, 2, 3, 4, 5, 6]);
        // Let go on the last tick of a lap, it goes straight on.
        assert_eq!(played(&sleep, Some(7), 20), [0, 1, 2, 3, 4, 2, 3, 4, 5, 6]);
        assert_eq!(played(&sleep, Some(8), 20), [0, 1, 2, 3, 4, 2, 3, 4, 2, 3, 4, 5, 6]);
        // Let go on the way in, it still plays one lap.
        assert_eq!(played(&sleep, Some(0), 20), [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_loop_to_the_end_has_no_way_out() {
        // Fainting: a collapse (0, 1), then its last tick, held.
        let faint = motion(3, Some((2, 3)));
        assert_eq!(played(&faint, None, 6), [0, 1, 2, 2, 2, 2]);
        assert_eq!(played(&faint, Some(4), 10), [0, 1, 2, 2, 2]);
        // An idle loops end to end; let go, it ends when its lap does.
        let idle = motion(3, Some((0, 3)));
        assert_eq!(played(&idle, None, 7), [0, 1, 2, 0, 1, 2, 0]);
        assert_eq!(played(&idle, Some(4), 10), [0, 1, 2, 0, 1, 2]);
    }

    #[test]
    fn tick_after_is_next_tick_taken_again_and_again() {
        for length in 1..7 {
            let loops = (0..length).flat_map(|from| (from + 1..=length).map(move |to| Some((from, to))));
            for r#loop in loops.chain([None]) {
                let m = motion(length, r#loop);
                for let_go in (0..20).map(Some).chain([None]) {
                    let mut tick = Some(0);
                    for t in 0..40 {
                        assert_eq!(m.tick_after(t, let_go), tick, "{m:?}, let go at {let_go:?}, after {t} ticks");
                        tick = tick.and_then(|k| m.next_tick(k, let_go.is_some_and(|at| at <= t)));
                    }
                }
            }
        }
    }

    const IDLE: usize = 0;
    const ATTACK: usize = 1;
    const SLEEP: usize = 2;
    const FAINT: usize = 3;
    /// No motion in view 0.
    const EMPTY: usize = 4;

    fn sprite() -> &'static Sprite {
        static SPRITE: std::sync::OnceLock<Sprite> = std::sync::OnceLock::new();
        SPRITE.get_or_init(|| {
            let motions = [
                Some(cued(motion(3, Some((0, 3))), &[(0, "blink")])),
                Some(cued(motion(2, None), &[(1, "strike"), (1, "shake")])),
                Some(cued(motion(7, Some((2, 5))), &[(3, "breath")])),
                Some(motion(3, Some((2, 3)))),
                None,
            ];
            let animations = motions.into_iter().map(|m| Animation { views: vec![m], ..Animation::default() }).collect();
            Sprite { views: vec![View::default()], animations, ..Sprite::default() }
        })
    }
    /// What the player shows each tick, as (animation, tick), and the cues
    /// reached there, given requests as (tick, animation), each made while
    /// its tick shows.
    fn run(requests: &[(u32, usize)], ticks: u32) -> (Vec<(usize, u32)>, Vec<Vec<&'static str>>) {
        let s = sprite();
        let mut player = Player::new(0);
        let (mut shown, mut cues) = (Vec::new(), Vec::new());
        for t in 0..ticks {
            shown.push((player.current, player.tick));
            for &(_, animation) in requests.iter().filter(|r| r.0 == t) {
                player.request(animation);
            }
            cues.push(player.advance(s));
        }
        (shown, cues)
    }

    #[test]
    fn from_the_base_a_request_starts_at_the_next_tick_and_the_base_follows_from_its_start() {
        assert_eq!(run(&[(1, ATTACK)], 6).0, [(IDLE, 0), (IDLE, 1), (ATTACK, 0), (ATTACK, 1), (IDLE, 0), (IDLE, 1)]);
        // Asked for again while it plays, the base starts over.
        assert_eq!(run(&[(2, IDLE)], 4).0, [(IDLE, 0), (IDLE, 1), (IDLE, 2), (IDLE, 0)]);
    }

    #[test]
    fn from_another_animation_the_one_playing_is_let_go_and_the_latest_request_waits_for_it() {
        let shown = run(&[(0, SLEEP), (6, FAINT), (7, ATTACK)], 14).0;
        let sleep: [(usize, u32); 10] = [0, 1, 2, 3, 4, 2, 3, 4, 5, 6].map(|t| (SLEEP, t));
        assert_eq!(shown, [&[(IDLE, 0)][..], &sleep, &[(ATTACK, 0), (ATTACK, 1), (IDLE, 0)]].concat());
        // Faint holds its last tick until let go, and then ends at once.
        assert_eq!(run(&[(0, FAINT), (4, IDLE)], 8).0, [(IDLE, 0), (FAINT, 0), (FAINT, 1), (FAINT, 2), (FAINT, 2), (IDLE, 0), (IDLE, 1), (IDLE, 2)]);
    }

    #[test]
    fn a_cut_starts_at_the_next_tick_whatever_plays() {
        let s = sprite();
        let mut player = Player::new(0);
        player.request(SLEEP);
        player.advance(s);
        player.advance(s);
        player.request(ATTACK);
        player.cut(FAINT);
        player.advance(s);
        assert_eq!((player.current, player.tick, player.waiting, player.let_go, player.cutting), (FAINT, 0, None, false, false));
    }

    #[test]
    fn an_animation_with_no_motion_in_the_view_ends_as_soon_as_it_starts() {
        assert_eq!(run(&[(1, EMPTY)], 4).0, [(IDLE, 0), (IDLE, 1), (IDLE, 0), (IDLE, 1)]);
        assert_eq!(run(&[(0, ATTACK), (2, EMPTY)], 5).0, [(IDLE, 0), (ATTACK, 0), (ATTACK, 1), (IDLE, 0), (IDLE, 1)]);
        // A base with no motion in the view stays, and draws nothing.
        let mut player = Player::new(1);
        player.advance(sprite());
        assert_eq!(player, Player::new(1));
    }

    #[test]
    fn a_cue_is_reached_each_time_its_tick_shows() {
        let (shown, cues) = run(&[(3, SLEEP), (10, ATTACK)], 17);
        let reached: Vec<_> = shown.iter().zip(&cues).filter(|(_, c)| !c.is_empty()).map(|(&(a, t), c)| (a, t, c.clone())).collect();
        assert_eq!(
            reached,
            [
                // The base's cue, on each lap.
                (IDLE, 0, vec!["blink"]),
                (IDLE, 0, vec!["blink"]),
                // Sleep's, on each lap of its loop.
                (SLEEP, 3, vec!["breath"]),
                (SLEEP, 3, vec!["breath"]),
                // Two cues on one tick.
                (ATTACK, 1, vec!["strike", "shake"]),
                (IDLE, 0, vec!["blink"]),
            ]
        );
    }

    /// Two parts: `body` moves and turns, `spark` shows only in the attack.
    /// Idle loops 4 ticks; attack plays 6; jab plays 2.
    fn moving() -> Sprite {
        let key = |value| vec![Key { tick: 0, value, ease: Default::default() }];
        let track = |part, x, rotation| {
            let mut t = Track { part, image: vec![(0, Some(0))], ..Track::default() };
            (t.numbers[X], t.numbers[ROTATION]) = (key(x), key(rotation));
            t
        };
        let animation = |length, r#loop, tracks| Animation { views: vec![Some(Motion { length, r#loop, tracks, cues: Vec::new() })], ..Animation::default() };
        Sprite {
            views: vec![View { parts: vec![ViewPart { part: 0, parent: None }, ViewPart { part: 1, parent: None }], ..View::default() }],
            animations: vec![
                animation(4, Some(Loop { from: 0, to: 4 }), vec![track(0, -8.0, 270.0)]),
                animation(6, None, vec![track(0, 0.0, 0.0), track(1, 4.0, 0.0)]),
                animation(2, None, vec![track(0, 8.0, 270.0)]),
            ],
            ..Sprite::default()
        }
    }
    /// Each part's x and rotation as drawn, or `None` where it is not drawn.
    fn drawn(player: &Player, s: &Sprite) -> Vec<Option<(f64, f64)>> {
        player.placements(s).iter().map(|p| p.map(|p| (p.x, p.rotation))).collect()
    }

    #[test]
    fn at_a_switch_parts_settle_over_four_ticks() {
        let s = moving();
        let mut player = Player::new(0);
        player.request(1);
        player.advance(&s);
        // A quarter of the way more each tick; the body turns the shorter way
        // round, from 270 (that is, -90) to 0. The spark was not drawn before
        // the switch, so it starts where the attack puts it.
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(drawn(&player, &s));
            player.advance(&s);
        }
        let spark = Some((4.0, 0.0));
        assert_eq!(seen, [vec![Some((-6.0, -67.5)), spark], vec![Some((-4.0, -45.0)), spark], vec![Some((-2.0, -22.5)), spark], vec![Some((0.0, 0.0)), spark], vec![Some((0.0, 0.0)), spark]]);
        assert_eq!(player.settle, None);
    }

    #[test]
    fn a_settling_part_turns_the_shorter_way_round() {
        let turned = |rotation| Placement { x: 0.0, y: 0.0, rotation, scale_x: 1.0, scale_y: 1.0 };
        let first = |old, new| settle(turned(old), turned(new), 0).rotation;
        // 350 to 10 goes through -5 (that is, 355); 10 to 350 through 365.
        assert_eq!((first(350.0, 10.0), first(10.0, 350.0), first(-90.0, 360.0)), (-5.0, 365.0, 292.5));
        // Exactly half a turn apart, the old rotation is taken half a turn above the new.
        assert_eq!((first(0.0, 180.0), first(180.0, 0.0)), (315.0, 135.0));
    }

    #[test]
    fn a_switch_while_settling_starts_from_where_the_parts_were_drawn() {
        let s = moving();
        let mut player = Player::new(0);
        player.request(2);
        player.advance(&s);
        // The jab settles from -8 toward 8: -4, then 0, and then it ends.
        assert_eq!(drawn(&player, &s), [Some((-4.0, 270.0)), None]);
        player.advance(&s);
        assert_eq!(drawn(&player, &s), [Some((0.0, 270.0)), None]);
        player.advance(&s);
        // Idle settles back from 0, where the body was drawn, not from 8,
        // where the jab put it.
        assert_eq!((player.current, player.tick), (0, 0));
        assert_eq!(drawn(&player, &s), [Some((-2.0, 270.0)), None]);
    }
}
