//! Playing animations: which tick of which animation a sprite shows as it
//! plays. This follows the specification's section of that name.
//!
//! Played on its own, a motion shows tick 0, 1, 2 and so on. Reaching its
//! loop's `to`, it goes back to `from`, lap after lap, until it is let go.
//! Let go, it finishes the lap it is on, plays on from `to` to its last tick,
//! and ends. With no loop, it plays from 0 to its last tick and ends.
use crate::sprite::{Loop, Motion, Sprite};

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
}

/// A sprite playing in one view, by the specification's rule for moving
/// between animations. The first animation is the base: it plays whenever
/// nothing else does. From the base, a requested animation starts at once;
/// from any other, the one playing is let go and the request waits for it to
/// end.
///
/// Each tick, a game draws `current` at `tick` and then calls
/// [`Player::advance`]. A request or cut made in between counts from the
/// tick drawn next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// The animation that starts when `current` ends. With none, the base
    /// starts again.
    pub waiting: Option<usize>,
}

impl Player {
    /// The base, playing from its tick 0.
    pub fn new(view: usize) -> Self {
        Self { view, base: 0, current: 0, tick: 0, let_go: false, waiting: None }
    }

    /// Ask for `animation`. From the base, it starts at once at its tick 0.
    /// From any other animation, the one playing is let go and `animation`
    /// starts when it ends; a later request takes its place.
    pub fn request(&mut self, sprite: &Sprite, animation: usize) {
        if self.current == self.base {
            self.start(sprite, animation);
        } else {
            self.let_go = true;
            self.waiting = Some(animation);
        }
    }

    /// Start `animation` at once at its tick 0, whatever is playing: an
    /// interruption, which a game may choose instead of a request.
    pub fn cut(&mut self, sprite: &Sprite, animation: usize) {
        self.waiting = None;
        self.start(sprite, animation);
    }

    /// One tick of play: on to the next tick or, where the animation ends,
    /// to tick 0 of the one waiting, or else of the base.
    pub fn advance(&mut self, sprite: &Sprite) {
        match motion(sprite, self.current, self.view).and_then(|m| m.next_tick(self.tick, self.let_go)) {
            Some(tick) => self.tick = tick,
            None => {
                let next = self.waiting.take().unwrap_or(self.base);
                self.start(sprite, next);
            }
        }
    }

    /// `animation` from its tick 0. An animation with no motion in this view
    /// ends as soon as it starts, except the base, which never ends: with no
    /// motion here, it draws nothing.
    fn start(&mut self, sprite: &Sprite, animation: usize) {
        (self.current, self.tick, self.let_go) = (animation, 0, false);
        if animation != self.base && motion(sprite, animation, self.view).is_none() {
            let next = self.waiting.take().unwrap_or(self.base);
            self.start(sprite, next);
        }
    }
}

fn motion(sprite: &Sprite, animation: usize, view: usize) -> Option<&Motion> {
    sprite.animations.get(animation)?.views.get(view)?.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::Animation;

    fn motion(length: u32, r#loop: Option<(u32, u32)>) -> Motion {
        Motion { length, r#loop: r#loop.map(|(from, to)| Loop { from, to }), tracks: Vec::new() }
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

    fn sprite() -> Sprite {
        let motions = [Some(motion(3, Some((0, 3)))), Some(motion(2, None)), Some(motion(7, Some((2, 5)))), Some(motion(3, Some((2, 3)))), None];
        Sprite { animations: motions.into_iter().map(|m| Animation { views: vec![m], ..Animation::default() }).collect(), ..Sprite::default() }
    }
    /// What the player shows each tick, given requests as (tick, animation),
    /// each made before that tick is drawn.
    fn run(requests: &[(u32, usize)], ticks: u32) -> Vec<(usize, u32)> {
        let s = sprite();
        let mut player = Player::new(0);
        let mut shown = Vec::new();
        for t in 0..ticks {
            for &(_, animation) in requests.iter().filter(|r| r.0 == t) {
                player.request(&s, animation);
            }
            shown.push((player.current, player.tick));
            player.advance(&s);
        }
        shown
    }

    #[test]
    fn from_the_base_a_request_starts_at_once_and_the_base_follows_from_its_start() {
        assert_eq!(run(&[(1, ATTACK)], 6), [(IDLE, 0), (ATTACK, 0), (ATTACK, 1), (IDLE, 0), (IDLE, 1), (IDLE, 2)]);
        // Asked for again while it plays, the base starts over.
        assert_eq!(run(&[(2, IDLE)], 4), [(IDLE, 0), (IDLE, 1), (IDLE, 0), (IDLE, 1)]);
    }

    #[test]
    fn from_another_animation_the_one_playing_is_let_go_and_the_latest_request_waits_for_it() {
        let sleep_then_attack = run(&[(0, SLEEP), (6, FAINT), (7, ATTACK)], 13);
        assert_eq!(sleep_then_attack, [(SLEEP, 0), (SLEEP, 1), (SLEEP, 2), (SLEEP, 3), (SLEEP, 4), (SLEEP, 2), (SLEEP, 3), (SLEEP, 4), (SLEEP, 5), (SLEEP, 6), (ATTACK, 0), (ATTACK, 1), (IDLE, 0)]);
        // Faint holds its last tick until let go, and then ends at once.
        assert_eq!(run(&[(0, FAINT), (4, IDLE)], 7), [(FAINT, 0), (FAINT, 1), (FAINT, 2), (FAINT, 2), (FAINT, 2), (IDLE, 0), (IDLE, 1)]);
    }

    #[test]
    fn a_cut_starts_at_once_from_anything() {
        let s = sprite();
        let mut player = Player::new(0);
        player.request(&s, SLEEP);
        player.advance(&s);
        player.request(&s, ATTACK);
        player.cut(&s, FAINT);
        assert_eq!(player, Player { current: FAINT, ..Player::new(0) });
    }

    #[test]
    fn an_animation_with_no_motion_in_the_view_ends_as_soon_as_it_starts() {
        assert_eq!(run(&[(1, EMPTY)], 3), [(IDLE, 0), (IDLE, 0), (IDLE, 1)]);
        assert_eq!(run(&[(0, ATTACK), (1, EMPTY)], 4), [(ATTACK, 0), (ATTACK, 1), (IDLE, 0), (IDLE, 1)]);
        // A base with no motion in the view stays, and draws nothing.
        let mut player = Player::new(1);
        player.advance(&sprite());
        assert_eq!(player, Player::new(1));
    }
}
