//! Schemas: reading the document, and what a check finds in a sprite.
use spu::{
    binary,
    schema::{Report, Schema, Shape, apart, matches},
    sprite::*,
};

const URL: &str = "https://example.net/schemas/critter/1.json";
const SCHEMA: &str = r#"{
  "spu-schema": 1,
  "url": "https://example.net/schemas/critter/1.json",
  "name": "Critter",
  "base": "idle",
  "rest": 0.1,
  "other-views": false,
  "views": [
    { "id": "front", "name": "Front", "lit": true },
    { "id": "back", "name": "Back" },
    { "id": "left", "name": "Left", "mirror": "right" },
    { "id": "right", "name": "Right", "must": false },
    { "id": "portrait", "name": "Portrait", "canvas": [8, 8] }
  ],
  "animations": [
    { "id": "idle", "name": "Idle", "in": ["*"], "loop": "whole" },
    { "id": "attack", "name": "Attack", "in": ["front", "back"], "loop": "once", "cues": ["strike"], "together": ["front", "back"] },
    { "id": "sleep", "name": "Sleep", "in": ["front"], "loop": "middle" },
    { "id": "walk", "name": "Walk", "loop": "whole", "rest": false, "fallback": "idle" },
    { "id": "frozen", "name": "Frozen", "loop": ["hold", "middle"] }
  ],
  "dials": [
    { "id": "color", "name": "Color", "choices": [{ "look": "shiny", "name": "Shiny", "must": true }] },
    { "id": "emotion", "name": "Emotion", "choices": [{ "look": "happy", "name": "Happy" }] }
  ]
}"#;

fn schema() -> Schema {
    Schema::read(SCHEMA.as_bytes()).unwrap()
}

/// A motion that shows the block at `x` on each tick listed, one tick each.
fn motion(xs: &[f64], r#loop: Option<(u32, u32)>, cues: &[(u32, &str)]) -> Motion {
    let keys = xs.iter().enumerate().map(|(t, &x)| Key { tick: t as u32, value: x, ease: Ease::Step }).collect();
    let mut track = Track { part: 0, image: vec![(0, Some(0))], ..Track::default() };
    track.numbers[X] = keys;
    Motion { length: xs.len() as u32, r#loop: r#loop.map(|(from, to)| Loop { from, to }), tracks: vec![track], cues: cues.iter().map(|&(tick, name)| Cue { tick, name: name.into() }).collect() }
}

/// A sprite that follows the schema: front, back and portrait, each an 8×8
/// canvas with a 4×4 block, and Idle, Attack and Sleep.
fn critter() -> Sprite {
    let view = |id: &str, lit: bool| {
        let color = ColorSheet { width: 4, height: 4, number: vec![1; 16], opacity: vec![255; 16] };
        let light = lit.then(|| LightSheet { width: 4, height: 4, data: [128, 128, 0, 0].repeat(16) });
        View { id: id.into(), name: id.into(), x: -4, y: -4, width: 8, height: 8, parts: vec![ViewPart { part: 0, parent: None }], color, light }
    };
    let place = Some(Place { x: 0, y: 0, width: 4, height: 4, offset_x: -2.0, offset_y: -2.0 });
    let idle = || Some(motion(&[0.0, 0.0], Some((0, 2)), &[]));
    let attack = || Some(motion(&[0.0, 2.0, 0.0], None, &[(1, "strike")]));
    let animation = |id: &str, views: Vec<Option<Motion>>| Animation { id: id.into(), name: String::new(), views };
    Sprite {
        name: "Critter".into(),
        version: 1,
        ticks_per_second: 60.0,
        schema: URL.into(),
        views: vec![view("front", true), view("back", false), view("portrait", false)],
        parts: vec![Part { id: "body".into(), name: "Body".into(), ..Part::default() }],
        drawings: vec![Drawing { id: "block".into(), name: "Block".into(), places: vec![place, place, place] }],
        palettes: vec![
            Palette { id: "normal".into(), name: "Normal".into(), colors: vec![[0, 0, 0, 255], [200, 40, 40, 255]] },
            Palette { id: "shiny".into(), name: "Shiny".into(), colors: vec![[0, 0, 0, 255], [40, 40, 200, 255]] },
        ],
        materials: vec![Material { name: "plain".into(), ..Material::default() }],
        variants: vec![Variant { id: "shiny".into(), name: "Shiny".into(), palette: Some(1), ..Variant::default() }],
        animations: vec![
            animation("idle", vec![idle(), idle(), idle()]),
            animation("attack", vec![attack(), attack(), None]),
            animation("sleep", vec![Some(motion(&[0.0, 0.0, 0.0, 0.0], Some((1, 3)), &[])), None, None]),
        ],
        ..Sprite::default()
    }
}

fn check(edit: impl FnOnce(&mut Sprite)) -> Report {
    let mut s = critter();
    edit(&mut s);
    // What is checked is a sprite a file can hold.
    let s = binary::read(&binary::write(&s).unwrap()).unwrap();
    schema().check(&s)
}
fn codes(r: &Report) -> Vec<&str> {
    r.missing.iter().map(|g| g.code.as_str()).collect()
}
fn says(r: &Report, code: &str) -> String {
    r.missing.iter().chain(&r.optional).find(|g| g.code == code).unwrap_or_else(|| panic!("no gap {code}")).text.clone()
}

#[test]
fn a_sprite_with_everything_asked_follows_its_schema() {
    let r = check(|_| {});
    assert!(r.follows(), "{:?}", r.missing);
    assert_eq!(r.met, r.musts);
    // schema, base; three views, lighting, canvas; idle ×3, attack ×2, sleep,
    // attack together; shiny.
    assert_eq!(r.musts, 2 + 5 + 7 + 1);
    // What it may add: the two side views are not there, so neither is said
    // to be mirrored; walk and frozen; the happy look.
    assert_eq!(r.optional.iter().map(|g| g.code.as_str()).collect::<Vec<_>>(), ["view:right", "animation:walk", "animation:frozen", "look:happy"]);
    assert_eq!(says(&r, "animation:walk"), "No Walk animation (walk): a game plays Idle");
    assert_eq!(says(&r, "animation:frozen"), "No Frozen animation (frozen): a game plays nothing for it");
    assert_eq!(says(&r, "look:happy"), "No Happy look (happy): the plain one shows");
}

#[test]
fn the_address_is_the_name() {
    let r = check(|s| s.schema = String::new());
    assert_eq!(codes(&r), ["schema"]);
    let r = check(|s| s.schema = "https://example.net/schemas/critter/2.json".into());
    assert_eq!(says(&r, "schema"), "The sprite names another schema, https://example.net/schemas/critter/2.json");
}

#[test]
fn a_missing_view_is_one_gap_and_what_it_would_hold_still_counts() {
    let whole = check(|_| {});
    let r = check(|s| {
        s.views.remove(2);
        s.drawings[0].places.remove(2);
        for a in &mut s.animations {
            a.views.remove(2);
        }
    });
    assert_eq!(codes(&r), ["view:portrait"]);
    assert_eq!(says(&r, "view:portrait"), "No Portrait view (portrait)");
    // The view, its canvas and its Idle.
    assert_eq!((r.musts, r.met), (whole.musts, whole.met - 3));
}

#[test]
fn views_are_checked_for_lighting_size_and_name() {
    let r = check(|s| {
        s.views[0].light = None;
        s.views[2].width = 9;
        s.views[1].id = "rear".into();
    });
    assert_eq!(codes(&r), ["light:front", "view:back", "canvas:portrait", "view:+rear"]);
    assert_eq!(says(&r, "view:+rear"), "The view rear is not one of the schema's");
    assert_eq!(says(&r, "canvas:portrait"), "The Portrait view (portrait) is 9 × 8; it must be 8 × 8");
}

#[test]
fn a_view_that_may_be_mirrored_is_no_gap() {
    let side = |s: &mut Sprite, id: &str| {
        let mut v = s.views[1].clone();
        v.id = id.into();
        s.views.push(v);
        let place = s.drawings[0].places[0];
        s.drawings[0].places.push(place);
        for a in &mut s.animations {
            let idle = (a.id == "idle").then(|| motion(&[0.0], Some((0, 1)), &[]));
            a.views.push(idle);
        }
    };
    let r = check(|s| side(s, "right"));
    assert!(r.follows());
    assert_eq!(says(&r, "view:left"), "No Left view (left): a game shows right mirrored");
    let r = check(|s| {
        side(s, "right");
        side(s, "left");
    });
    assert!(r.follows() && !r.optional.iter().any(|g| g.code.starts_with("view:")));
}

#[test]
fn an_animation_is_asked_for_view_by_view() {
    let r = check(|s| s.animations[1].views[1] = None);
    assert_eq!(codes(&r), ["animation:attack"]);
    assert_eq!(says(&r, "animation:attack"), "Attack is missing in back");
    let r = check(|s| {
        s.animations.remove(1);
    });
    assert_eq!(says(&r, "animation:attack"), "No Attack animation (attack)");
    let r = check(|s| s.animations.swap(1, 2));
    assert!(r.follows(), "only the first animation's place matters");
    let r = check(|s| {
        for motion in s.animations[1].views.iter_mut().flatten() {
            motion.r#loop = Some(Loop { from: 0, to: 3 });
        }
        s.animations.swap(0, 1);
    });
    assert!(codes(&r).contains(&"base"));
    assert_eq!(says(&r, "base"), "The first animation is attack; the base must be idle");
}

#[test]
fn loops_cues_and_timing_are_checked_where_an_animation_is() {
    let r = check(|s| {
        let attack = &mut s.animations[1];
        attack.views[0].as_mut().unwrap().cues.clear();
        attack.views[1].as_mut().unwrap().r#loop = Some(Loop { from: 1, to: 2 });
        s.animations[2].views[0].as_mut().unwrap().r#loop = Some(Loop { from: 1, to: 4 });
    });
    assert_eq!(codes(&r), ["together:attack", "cue:attack:strike", "loop:attack", "loop:sleep"]);
    assert_eq!(says(&r, "cue:attack:strike"), "Attack has no strike cue in front");
    assert_eq!(says(&r, "loop:attack"), "Attack must play once, with no loop in back");
    assert_eq!(says(&r, "loop:sleep"), "Sleep must have a way in, a loop and a way out in front");
    assert_eq!(says(&r, "together:attack"), "Attack must have the same length, loop and cues in front and back");

    // In a view where it is not a must, an animation the sprite has is held
    // to the same rules; one the schema does not know is held to `rest` only.
    let r = check(|s| {
        s.animations[2].views[1] = Some(motion(&[0.0, 0.0], Some((0, 2)), &[]));
        s.animations.push(Animation { id: "frozen".into(), name: String::new(), views: vec![Some(motion(&[0.0, 0.0, 0.0], Some((1, 3)), &[])), None, None] });
        s.animations.push(Animation { id: "roar".into(), name: "Roar".into(), views: vec![Some(motion(&[0.0, 4.0], None, &[])), None, None] });
    });
    assert_eq!(codes(&r), ["loop:sleep", "end:roar"]);
    assert_eq!(says(&r, "loop:sleep"), "Sleep must have a way in, a loop and a way out in back");
    assert_eq!(says(&r, "end:roar"), "Roar does not end in the pose of idle's first tick in front");
}

#[test]
fn every_animation_starts_and_ends_at_rest_within_what_the_schema_allows() {
    // The block is 16 pixels. One pixel to the side, 8 differ: half.
    let r = check(|s| s.animations[1].views[0] = Some(motion(&[1.0, 2.0, 0.0], None, &[(1, "strike")])));
    assert_eq!(codes(&r), ["start:attack"]);
    let r = check(|s| s.animations[1].views[1] = Some(motion(&[0.0, 2.0, 1.0], None, &[(1, "strike")])));
    assert_eq!(says(&r, "end:attack"), "Attack does not end in the pose of idle's first tick in back");
    // A loop that runs to the motion's end never plays a last tick of its own.
    let r = check(|s| s.animations.push(Animation { id: "frozen".into(), name: String::new(), views: vec![Some(motion(&[0.0, 3.0], Some((1, 2)), &[])), None, None] }));
    assert!(r.follows(), "{:?}", r.missing);
    // An animation may be let off.
    let r = check(|s| s.animations.push(Animation { id: "walk".into(), name: String::new(), views: vec![Some(motion(&[3.0, 2.0], Some((0, 2)), &[])), None, None] }));
    assert!(r.follows(), "{:?}", r.missing);

    let s = critter();
    let at = |x: f64| {
        let mut moved = s.clone();
        moved.animations[0].views[0] = Some(motion(&[x], Some((0, 1)), &[]));
        spu::picture::picture(&moved, 0, 0, 0.0, &[])
    };
    assert_eq!(apart(&at(0.0), &at(0.0)), 0.0);
    assert_eq!(apart(&at(0.0), &at(1.0)), 0.5);
    assert_eq!(apart(&at(0.0), &at(9.0)), 1.0, "moved off the canvas, nothing is drawn");
}

#[test]
fn a_look_is_a_must_or_falls_back_to_the_plain_one() {
    let r = check(|s| s.variants.clear());
    assert_eq!(codes(&r), ["look:shiny"]);
    let r = check(|s| s.variants.push(Variant { id: "happy".into(), name: "Happy".into(), ..Variant::default() }));
    assert!(r.follows() && !r.optional.iter().any(|g| g.code == "look:happy"));
}

#[test]
fn a_report_says_itself_as_json() {
    let r = check(|s| s.variants.clear());
    let json = r.json();
    assert_eq!(json["follows"], false);
    assert_eq!(json["missing"][0]["code"], "look:shiny");
    assert_eq!(json["missing"][0]["text"], "No Shiny look (shiny)");
    assert_eq!(json["musts"].as_u64().unwrap(), json["met"].as_u64().unwrap() + 1);
}

#[test]
fn patterns_name_views_by_id_or_by_how_they_start() {
    assert!(matches("map-*", "map-up") && matches("*", "portrait") && matches("portrait", "portrait"));
    assert!(!matches("map-*", "battle-front") && !matches("map", "map-up"));
}

#[test]
fn the_ways_a_motion_loops() {
    assert_eq!(Shape::of(&motion(&[0.0; 4], None, &[])), Shape::Once);
    assert_eq!(Shape::of(&motion(&[0.0; 4], Some((0, 4)), &[])), Shape::Whole);
    assert_eq!(Shape::of(&motion(&[0.0; 4], Some((3, 4)), &[])), Shape::Hold);
    assert_eq!(Shape::of(&motion(&[0.0; 4], Some((1, 3)), &[])), Shape::Middle);
}

#[test]
fn a_schema_that_does_not_make_sense_is_refused() {
    let broken = |from: &str, to: &str| {
        assert!(SCHEMA.contains(from), "{from}");
        format!("{:#}", Schema::read(SCHEMA.replacen(from, to, 1).as_bytes()).unwrap_err())
    };
    assert!(broken("\"spu-schema\": 1", "\"spu-schema\": 2").contains("form 2"));
    assert!(broken("\"base\": \"idle\"", "\"base\": \"stand\"").contains("stand"));
    assert!(broken("\"mirror\": \"right\"", "\"mirror\": \"east\"").contains("east"));
    assert!(broken("\"fallback\": \"idle\"", "\"fallback\": \"rest\"").contains("rest"));
    assert!(broken("\"loop\": \"middle\"", "\"loop\": \"twice\"").contains("twice"));
    assert!(broken("\"in\": [\"front\"]", "\"in\": [\"side-*\"]").contains("side-*"));
    assert!(broken("\"lit\": true", "\"lighting\": true").contains("lighting"), "a key the form does not have is an error");
    assert!(broken("\"rest\": 0.1", "\"rest\": 3").contains("rest"));
    assert!(broken("\"id\": \"back\"", "\"id\": \"front\"").contains("front"));
    assert!(Schema::read(b"not json").is_err());
    assert_eq!(schema().url, URL);
}
