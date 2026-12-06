//! Runs the conformance suite in `conformance/` against this implementation,
//! then checks a few of its pictures and playing orders from first
//! principles, so the expected results are not merely whatever the reference
//! library happened to produce.
use serde_json::Value;
use spu::{
    binary,
    picture::{Frame, picture_named},
    play::Player,
    sprite::{Extra, Sprite},
};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("conformance")
}
fn manifest() -> Value {
    serde_json::from_slice(&std::fs::read(root().join("manifest.json")).unwrap()).unwrap()
}
fn open(name: &str) -> Sprite {
    binary::read(&std::fs::read(root().join(format!("valid/{name}.spu"))).unwrap()).unwrap()
}
fn draw(name: &str, animation: &str, tick: f64, variants: &[&str]) -> Frame {
    picture_named(&open(name), "front", animation, tick, variants).unwrap()
}
/// What a view shows each tick, as (animation, tick, cues reached), with
/// each request made as (tick, animation) while its tick shows.
fn play(s: &Sprite, view: &str, requests: &[(u64, &str)], ticks: usize) -> Vec<(String, u32, Vec<String>)> {
    let mut player = Player::new(s.view(view).unwrap());
    let mut shown = Vec::new();
    for t in 0..ticks as u64 {
        let (animation, tick) = (s.animations[player.current].id.clone(), player.tick);
        for (_, id) in requests.iter().filter(|r| r.0 == t) {
            player.request(s.animation(id).unwrap());
        }
        shown.push((animation, tick, player.advance(s).into_iter().map(String::from).collect()));
    }
    shown
}

const MARK: [&str; 6] = ["1111.", "1....", "122..", "1....", "1..3.", "1..44"];
const NORMAL: [[u8; 4]; 5] = [[0; 4], [0xd0, 0x20, 0x20, 255], [0x20, 0xa0, 0x40, 255], [0x20, 0x40, 0xd0, 255], [0xf0, 0xc0, 0x20, 0x80]];
const SHINY: [[u8; 4]; 5] = [[0; 4], [0x20, 0x80, 0xd0, 255], [0xd0, 0xa0, 0x20, 255], [0xa0, 0x20, 0xc0, 255], [255, 255, 255, 0x80]];
const GHOST: [[u8; 4]; 5] = [[0; 4], [0x20, 0x80, 0xd0, 255], [0; 4], [0xa0, 0x20, 0xc0, 0x40], [255, 255, 255, 0x80]];

/// A 24×24 canvas centered on the origin with the mark's texel `(u, v)`
/// at sprite pixel `place(u, v)`.
fn expected(colors: &[[u8; 4]; 5], place: impl Fn(i32, i32) -> (i32, i32)) -> Frame {
    let mut pixels = vec![0; 24 * 24 * 4];
    for (v, row) in MARK.iter().enumerate() {
        for (u, c) in row.bytes().enumerate() {
            if c != b'.' {
                let (x, y) = place(u as i32, v as i32);
                let i = (((y + 12) * 24 + x + 12) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&colors[(c - b'0') as usize]);
            }
        }
    }
    Frame { width: 24, height: 24, pixels }
}

#[test]
fn every_valid_file_draws_its_expected_pictures() {
    let mut frames = 0;
    for case in manifest()["valid"].as_array().unwrap() {
        let file = case["file"].as_str().unwrap();
        let sprite = binary::read(&std::fs::read(root().join(file)).unwrap()).unwrap_or_else(|e| panic!("{file}: {e:#}"));
        for frame in case["frames"].as_array().unwrap() {
            let variants: Vec<&str> = frame["variants"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            let got = picture_named(&sprite, frame["view"].as_str().unwrap(), frame["animation"].as_str().unwrap(), frame["tick"].as_f64().unwrap(), &variants).unwrap();
            let path = frame["expected"].as_str().unwrap();
            let want = Frame::from_png(&std::fs::read(root().join(path)).unwrap()).unwrap();
            assert!(got == want, "{file} does not match {path}");
            frames += 1;
        }
    }
    assert!(frames >= 70);
}

#[test]
fn every_valid_file_plays_as_listed() {
    let (mut plays, mut pictures) = (0, 0);
    for case in manifest()["valid"].as_array().unwrap() {
        let file = case["file"].as_str().unwrap();
        let sprite = binary::read(&std::fs::read(root().join(file)).unwrap()).unwrap();
        for p in case["playing"].as_array().unwrap() {
            let mut player = Player::new(sprite.view(p["view"].as_str().unwrap()).unwrap());
            for (t, want) in p["shown"].as_array().unwrap().iter().enumerate() {
                let about = format!("{file}, tick {t}: {}", p["about"]);
                let got = (sprite.animations[player.current].id.as_str(), u64::from(player.tick));
                assert_eq!(got, (want["animation"].as_str().unwrap(), want["tick"].as_u64().unwrap()), "{about}");
                if let Some(path) = want["expected"].as_str() {
                    assert!(player.picture(&sprite, &[]) == Frame::from_png(&std::fs::read(root().join(path)).unwrap()).unwrap(), "{about}: the picture does not match {path}");
                    pictures += 1;
                }
                for r in p["requests"].as_array().unwrap().iter().filter(|r| r["tick"].as_u64() == Some(t as u64)) {
                    let animation = sprite.animation(r["animation"].as_str().unwrap()).unwrap();
                    if r["cut"].as_bool().unwrap() { player.cut(animation) } else { player.request(animation) }
                }
                let cues: Vec<&str> = want["cues"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
                assert_eq!(player.advance(&sprite), cues, "{about}");
            }
            plays += 1;
        }
    }
    assert!(plays >= 8 && pictures >= 13);
}

#[test]
fn every_invalid_file_is_refused() {
    let cases = manifest();
    let cases = cases["invalid"].as_array().unwrap();
    assert!(cases.len() >= 35);
    for case in cases {
        let file = case["file"].as_str().unwrap();
        let bytes = std::fs::read(root().join(file)).unwrap();
        assert!(binary::read(&bytes).is_err(), "{file} must be refused: {}", case["about"]);
    }
}

#[test]
fn a_still_drawing_is_itself_on_the_canvas() {
    let still = expected(&NORMAL, |u, v| (u, v));
    assert!(draw("still", "main", 0.0, &[]) == still);
    assert!(draw("unknown-fields", "main", 0.0, &[]) == still);
    assert!(draw("materials-do-not-change-the-reference", "main", 0.0, &[]) == still);
}

#[test]
fn palettes_come_from_the_file_and_variants_swap_them() {
    assert!(draw("palettes-and-variants", "main", 0.0, &[]) == expected(&NORMAL, |u, v| (u, v)));
    assert!(draw("palettes-and-variants", "main", 0.0, &["shiny"]) == expected(&SHINY, |u, v| (u, v)));
    // The last variant naming a palette wins, whatever else is active.
    assert!(draw("palettes-and-variants", "main", 0.0, &["shiny", "hat"]) == draw("palettes-and-variants", "main", 0.0, &["hat", "shiny"]));
    // A palette color's own opacity multiplies the pixel's.
    assert!(draw("palette-opacity", "main", 0.0, &["ghost"]) == expected(&GHOST, |u, v| (u, v)));
}

#[test]
fn quarter_turns_and_mirrors_move_whole_pixels() {
    let turn = |tick| draw("rotation-and-scale", "main", tick, &[]);
    assert!(turn(0.0) == expected(&NORMAL, |u, v| (u, v)));
    // Clockwise on screen, +Y down: (u, v) lands at (-v - 1, u).
    assert!(turn(1.0) == expected(&NORMAL, |u, v| (-v - 1, u)));
    assert!(turn(2.0) == expected(&NORMAL, |u, v| (-u - 1, -v - 1)));
    assert!(turn(3.0) == expected(&NORMAL, |u, v| (v, -u - 1)));
    assert!(turn(6.0) == turn(3.0));
    assert!(turn(8.0) == expected(&NORMAL, |u, v| (-u - 1, v)));
    // Scaled to nothing, a part draws nothing.
    assert!(turn(12.0).pixels.iter().all(|&b| b == 0));
}

#[test]
fn the_first_key_holds_before_its_tick_and_a_key_past_the_end_still_pulls() {
    let at = |tick| draw("first-and-last-keys", "main", tick, &[]);
    assert!(at(0.0) == expected(&NORMAL, |u, v| (u - 8, v)), "the first key holds before its tick");
    assert!(at(2.0) == at(0.0));
    assert!(at(7.0) == expected(&NORMAL, |u, v| (u - 3, v)), "moving toward a key past the end");
}

#[test]
fn a_loop_repeats_until_let_go_then_the_motion_finishes_its_lap_and_plays_its_way_out() {
    let s = open("playing-animations");
    let named = |list: &[(&str, u32, &[&str])]| list.iter().map(|&(a, t, c)| (a.to_owned(), t, c.iter().map(|c| c.to_string()).collect())).collect::<Vec<_>>();
    // Asked for while idle's tick 0 shows, sleep starts on the next tick. It
    // falls asleep (ticks 0 and 1) and breathes (2 to 4), reaching its cue on
    // tick 3 every lap. Let go while its tick 2 shows, it finishes that lap
    // and wakes up (5 and 6). Attack plays once, with two cues on tick 1, and
    // then the base starts over.
    let sleep = [0, 1, 2, 3, 4, 2, 3, 4, 5, 6].map(|t| ("sleep", t, if t == 3 { &["breath"][..] } else { &[] }));
    let then = [("attack", 0, &[][..]), ("attack", 1, &["strike", "shake"]), ("attack", 2, &[]), ("idle", 0, &[])];
    assert_eq!(play(&s, "front", &[(0, "sleep"), (6, "attack")], 15), named(&[&[("idle", 0, &[][..])][..], &sleep, &then].concat()));
    let motion = s.animations[s.animation("sleep").unwrap()].views[0].as_ref().unwrap();
    assert_eq!((0..20).map_while(|t| motion.tick_after(t, Some(5))).collect::<Vec<_>>(), sleep.map(|s| s.1));
}

#[test]
fn at_a_switch_the_parts_settle_into_the_new_animation() {
    let s = open("settling");
    let mut player = Player::new(0);
    player.advance(&s);
    player.request(1);
    player.advance(&s);
    // A quarter of the way, on the attack's first tick. The body (now the
    // half-faded block) is at x = -6; the fin has turned from 270 the shorter
    // way, to 292.5 (written -67.5); the spark, which idle does not draw,
    // starts where the attack puts it.
    let at: Vec<_> = player.placements(&s).into_iter().map(|p| p.map(|p| (p.x, p.y, p.rotation))).collect();
    assert_eq!(at, [Some((-6.0, -6.0, 0.0)), Some((3.0, -4.0, -67.5)), Some((-4.0, 6.0, 0.0))]);
    // On its fourth tick the attack draws as it does on its own.
    for _ in 0..3 {
        player.advance(&s);
    }
    assert!(player.picture(&s, &[]) == picture_named(&s, "front", "attack", 3.0, &[]).unwrap());
}

#[test]
fn extra_parts_show_only_when_a_look_shows_them() {
    let s = open("extra-parts");
    let draw = |looks: &[&str]| picture_named(&s, "front", "main", 0.0, looks).unwrap();
    assert!(draw(&[]) == expected(&NORMAL, |u, v| (u, v)), "an extra part is hidden by default");
    assert!(draw(&["with-hat"]) != draw(&[]));
    assert!(draw(&["with-hat", "no-hat"]) == draw(&[]) && draw(&["no-hat", "with-hat"]) == draw(&["with-hat"]), "the later look wins");
}

#[test]
fn each_view_keeps_its_own_length() {
    let s = open("two-views");
    assert!(picture_named(&s, "back", "main", 1.0, &[]).unwrap() == expected(&NORMAL, |u, v| (u + 2, v)));
    assert!(picture_named(&s, "front", "main", 0.0, &[]).unwrap() == expected(&NORMAL, |u, v| (u, v)));
    let motion = |view: usize| s.animations[0].views[view].as_ref().unwrap();
    assert_eq!(motion(1).tick_after(4, None), Some(1), "the back view loops every 3 ticks");
    assert_eq!(motion(0).tick_after(2, None), Some(0), "the front view loops every tick");
    assert!(picture_named(&s, "back", "front-only", 0.0, &[]).unwrap().pixels.iter().all(|&b| b == 0));
}

#[test]
fn a_sprite_keeps_the_schema_it_names() {
    let bytes = std::fs::read(root().join("valid/names-a-schema.spu")).unwrap();
    let sprite = binary::read(&bytes).unwrap();
    assert_eq!(sprite.schema, "https://example.net/schemas/mark/1.json");
    assert_eq!(binary::write(&sprite).unwrap(), bytes);
    assert!(draw("names-a-schema", "main", 0.0, &[]) == draw("still", "main", 0.0, &[]), "naming a schema changes no picture");
    assert!(open("still").schema.is_empty());
}

#[test]
fn what_a_reader_does_not_understand_survives_saving() {
    let bytes = std::fs::read(root().join("valid/unknown-fields.spu")).unwrap();
    let sprite = binary::read(&bytes).unwrap();
    assert_eq!(sprite.unknown, vec![(*b"note", b"A chunk this reader does not know.".to_vec())]);
    assert_eq!(sprite.extras, vec![Extra { path: "notes/readme.txt".into(), bytes: b"Extras are kept.".to_vec() }]);
    assert_eq!(binary::write(&sprite).unwrap(), bytes, "reading and writing a file gives the same bytes");
}
