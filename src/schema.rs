//! Schemas: what a kind of sprite must hold, and checking a sprite against
//! one. `docs/schemas.md` describes the document this reads.
//!
//! The format says what a sprite can hold; a schema says what the sprites of
//! one game or library do hold: which views, which animations and how each
//! loops, which cues and looks. A sprite names its schema by address
//! ([`Sprite::schema`]). Drawing a sprite never needs the schema.
use crate::{
    picture::{Frame, picture},
    sprite::*,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

/// The form of schema document this crate reads: its `spu-schema` number.
pub const FORM: u64 = 1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schema {
    /// The schema's address, which is its name.
    pub url: String,
    pub name: String,
    pub about: String,
    /// The id the first animation must have.
    pub base: Option<String>,
    /// Every animation starts in the pose of the base's first tick, and
    /// every one that ends, ends in it: the share of that picture's pixels
    /// by which the two outlines may differ (see [`apart`]). `None`: no rule.
    pub rest: Option<f64>,
    /// Whether a sprite may have views the schema does not list.
    pub other_views: bool,
    pub views: Vec<ViewRule>,
    pub animations: Vec<AnimationRule>,
    pub dials: Vec<Dial>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewRule {
    pub id: String,
    pub name: String,
    pub about: String,
    pub must: bool,
    /// The view a game shows mirrored when a sprite leaves this one out.
    pub mirror: Option<String>,
    /// The view must have a Light sheet.
    pub lit: bool,
    /// The canvas's exact width and height.
    pub canvas: Option<(u32, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationRule {
    pub id: String,
    pub name: String,
    pub about: String,
    /// The views it is a must in: ids, or patterns ending in `*`.
    pub views: Vec<String>,
    /// The loops it may have; empty allows any.
    pub shapes: Vec<Shape>,
    /// Cues every motion of it has.
    pub cues: Vec<String>,
    /// What a game plays where a sprite does not have it; `None`: nothing.
    pub fallback: Option<String>,
    /// `Some(false)`: the schema's `rest` does not apply to it.
    pub rest: Option<bool>,
    /// Views whose motions have the same length, loop and cues.
    pub together: Vec<String>,
}

/// How a motion loops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// No loop: it plays once.
    Once,
    /// From its first tick to its length.
    Whole,
    /// From after its first tick to its length: a way in, then it holds.
    Hold,
    /// A way in, a loop and a way out.
    Middle,
}
impl Shape {
    const ALL: [(&'static str, Shape, &'static str); 4] = [
        ("once", Shape::Once, "play once, with no loop"),
        ("whole", Shape::Whole, "loop from its first tick to its last"),
        ("hold", Shape::Hold, "have a way in and then loop to its last tick"),
        ("middle", Shape::Middle, "have a way in, a loop and a way out"),
    ];
    pub fn of(motion: &Motion) -> Shape {
        match motion.r#loop {
            None => Shape::Once,
            Some(l) if l.to < motion.length && l.from > 0 => Shape::Middle,
            Some(l) if l.from > 0 => Shape::Hold,
            // A loop from tick 0 that stops short of the end has a way out
            // and no way in; it is nearest to a whole loop.
            Some(_) => Shape::Whole,
        }
    }
    fn says(self) -> &'static str {
        Self::ALL.iter().find(|s| s.1 == self).unwrap().2
    }
}

/// One thing about the sprite that a person or a game chooses: its color,
/// its eyes, its emotion. At most one choice of a dial is active at a time;
/// with none, the sprite's plain look shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dial {
    pub id: String,
    pub name: String,
    pub about: String,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// The id of the sprite's look (variant).
    pub look: String,
    pub name: String,
    pub about: String,
    pub must: bool,
}

/// Something a sprite does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// What kind of thing, and which: `view:portrait`, `animation:attack`,
    /// `cue:attack:strike`, `look:shiny`. The same for every sprite with the
    /// same gap.
    pub code: String,
    /// The gap in a sentence.
    pub text: String,
}

/// A sprite checked against a schema.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// How many things the schema asks of this sprite, and how many it has.
    pub musts: usize,
    pub met: usize,
    /// What the schema asks for and the sprite does not have. Empty: the
    /// sprite follows the schema.
    pub missing: Vec<Gap>,
    /// What the schema allows a sprite to leave out, and this one does.
    pub optional: Vec<Gap>,
}
impl Report {
    pub fn follows(&self) -> bool {
        self.missing.is_empty()
    }
    pub fn json(&self) -> Value {
        let list = |gaps: &[Gap]| gaps.iter().map(|g| json!({"code": g.code, "text": g.text})).collect::<Vec<_>>();
        json!({"follows": self.follows(), "musts": self.musts, "met": self.met, "missing": list(&self.missing), "optional": list(&self.optional)})
    }
}

/// Whether `pattern` names `id`: the same text, or a start followed by `*`.
pub fn matches(pattern: &str, id: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(start) => id.starts_with(start),
        None => pattern == id,
    }
}

/// How far `other`'s outline is from `rest`'s: the pixels one picture
/// draws and the other does not, as a share of the pixels `rest` draws.
/// Colors do not count, so shut eyes or a flickering flame are no
/// difference.
pub fn apart(rest: &Frame, other: &Frame) -> f64 {
    if (rest.width, rest.height) != (other.width, other.height) {
        return f64::INFINITY;
    }
    let drawn = |f: &Frame| f.pixels.chunks_exact(4).map(|p| p[3] > 0).collect::<Vec<_>>();
    let (a, b) = (drawn(rest), drawn(other));
    let differ = a.iter().zip(&b).filter(|(a, b)| a != b).count();
    let solid = a.iter().filter(|&&d| d).count();
    if differ == 0 { 0.0 } else { differ as f64 / solid.max(1) as f64 }
}

fn text(v: &Value, key: &str) -> Result<String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => bail!("\"{key}\" must be text"),
    }
}
fn id(v: &Value, key: &str) -> Result<String> {
    let s = text(v, key)?;
    ensure!(!s.is_empty(), "\"{key}\" is missing");
    Ok(s)
}
fn flag(v: &Value, key: &str, default: bool) -> Result<bool> {
    match v.get(key) {
        None => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => bail!("\"{key}\" must be true or false"),
    }
}
fn list<'a>(v: &'a Value, key: &str) -> Result<&'a [Value]> {
    match v.get(key) {
        None => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => bail!("\"{key}\" must be a list"),
    }
}
fn texts(v: &Value, key: &str) -> Result<Vec<String>> {
    list(v, key)?.iter().map(|t| t.as_str().map(str::to_owned).with_context(|| format!("\"{key}\" must be a list of text"))).collect()
}
fn only(v: &Value, what: &str, keys: &[&str]) -> Result<()> {
    let map = v.as_object().with_context(|| format!("{what} must be an object"))?;
    for key in map.keys() {
        ensure!(keys.contains(&key.as_str()), "{what} has \"{key}\", which this form of schema does not have");
    }
    Ok(())
}
fn unique<'a>(ids: impl Iterator<Item = &'a str>, what: &str) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        ensure!(seen.insert(id), "Two {what}s have the id {id}");
    }
    Ok(())
}

impl Schema {
    /// Read a schema document.
    pub fn read(bytes: &[u8]) -> Result<Schema> {
        let v: Value = serde_json::from_slice(bytes).context("A schema is a JSON document")?;
        only(&v, "The schema", &["spu-schema", "url", "name", "about", "base", "rest", "other-views", "views", "animations", "dials"])?;
        let form = v.get("spu-schema").and_then(Value::as_u64).context("\"spu-schema\" is missing: the number of the form the document is written in")?;
        ensure!(form == FORM, "The document is in form {form} of schemas; this reader reads form {FORM}");
        let mut s = Schema { url: id(&v, "url")?, name: text(&v, "name")?, about: text(&v, "about")?, other_views: flag(&v, "other-views", true)?, ..Schema::default() };
        s.base = Some(text(&v, "base")?).filter(|b| !b.is_empty());
        s.rest = match v.get("rest") {
            None => None,
            Some(n) => Some(n.as_f64().filter(|n| (0.0..=1.0).contains(n)).context("\"rest\" must be a number from 0 to 1")?),
        };
        for r in list(&v, "views")? {
            (|| -> Result<()> {
                only(r, "A view", &["id", "name", "about", "must", "mirror", "lit", "canvas"])?;
                let mirror = Some(text(r, "mirror")?).filter(|m| !m.is_empty());
                let canvas = match r.get("canvas") {
                    None => None,
                    Some(c) => {
                        let side = |i: usize| c.get(i).and_then(Value::as_u64).filter(|&n| (1..=u64::from(MAX_CANVAS)).contains(&n)).context("\"canvas\" must be a width and a height");
                        ensure!(c.as_array().is_some_and(|a| a.len() == 2), "\"canvas\" must be a width and a height");
                        Some((side(0)? as u32, side(1)? as u32))
                    }
                };
                s.views.push(ViewRule { id: id(r, "id")?, name: text(r, "name")?, about: text(r, "about")?, must: flag(r, "must", mirror.is_none())?, mirror, lit: flag(r, "lit", false)?, canvas });
                Ok(())
            })()
            .with_context(|| format!("View {}", r.get("id").and_then(Value::as_str).unwrap_or("?")))?;
        }
        for r in list(&v, "animations")? {
            (|| -> Result<()> {
                only(r, "An animation", &["id", "name", "about", "in", "loop", "cues", "fallback", "rest", "together"])?;
                let shapes = match r.get("loop") {
                    None => Vec::new(),
                    Some(Value::String(one)) => vec![one.clone()],
                    Some(_) => texts(r, "loop")?,
                };
                let shapes = shapes
                    .iter()
                    .map(|name| Shape::ALL.iter().find(|s| s.0 == name).map(|s| s.1).with_context(|| format!("\"loop\" is once, whole, hold or middle, not {name}")))
                    .collect::<Result<_>>()?;
                let rest = match r.get("rest") {
                    None => None,
                    Some(_) => Some(flag(r, "rest", false)?),
                };
                s.animations.push(AnimationRule {
                    id: id(r, "id")?,
                    name: text(r, "name")?,
                    about: text(r, "about")?,
                    views: texts(r, "in")?,
                    shapes,
                    cues: texts(r, "cues")?,
                    fallback: Some(text(r, "fallback")?).filter(|f| !f.is_empty()),
                    rest,
                    together: texts(r, "together")?,
                });
                Ok(())
            })()
            .with_context(|| format!("Animation {}", r.get("id").and_then(Value::as_str).unwrap_or("?")))?;
        }
        for r in list(&v, "dials")? {
            (|| -> Result<()> {
                only(r, "A dial", &["id", "name", "about", "choices"])?;
                let mut dial = Dial { id: id(r, "id")?, name: text(r, "name")?, about: text(r, "about")?, choices: Vec::new() };
                for c in list(r, "choices")? {
                    only(c, "A choice", &["look", "name", "about", "must"])?;
                    dial.choices.push(Choice { look: id(c, "look")?, name: text(c, "name")?, about: text(c, "about")?, must: flag(c, "must", false)? });
                }
                s.dials.push(dial);
                Ok(())
            })()
            .with_context(|| format!("Dial {}", r.get("id").and_then(Value::as_str).unwrap_or("?")))?;
        }
        s.validate()?;
        Ok(s)
    }

    fn validate(&self) -> Result<()> {
        unique(self.views.iter().map(|v| v.id.as_str()), "view")?;
        unique(self.animations.iter().map(|a| a.id.as_str()), "animation")?;
        unique(self.dials.iter().map(|d| d.id.as_str()), "dial")?;
        unique(self.dials.iter().flat_map(|d| &d.choices).map(|c| c.look.as_str()), "choice")?;
        for v in &self.views {
            if let Some(m) = &v.mirror {
                ensure!(self.views.iter().any(|o| o.id == *m && o.mirror.is_none()), "View {} mirrors {m}, which is not a view of its own in the schema", v.id);
            }
        }
        for a in &self.animations {
            for pattern in a.views.iter().chain(&a.together) {
                ensure!(self.views.iter().any(|v| matches(pattern, &v.id)), "Animation {} names {pattern}, which is no view of the schema", a.id);
            }
            if let Some(f) = &a.fallback {
                ensure!(*f != a.id && self.animations.iter().any(|o| o.id == *f), "Animation {} falls back to {f}, which is not another animation of the schema", a.id);
            }
        }
        if let Some(base) = &self.base {
            ensure!(self.animations.iter().any(|a| a.id == *base), "The base, {base}, is not an animation of the schema");
        }
        Ok(())
    }

    /// What `s` has and lacks of what this schema asks.
    pub fn check(&self, s: &Sprite) -> Report {
        let mut r = Report::default();
        // One must, met or not.
        fn must(r: &mut Report, met: bool) -> bool {
            r.musts += 1;
            r.met += usize::from(met);
            met
        }
        let label = |name: &str, id: &str| if name.is_empty() { id.to_owned() } else { name.to_owned() };
        let join = |list: &[String]| match list {
            [] => String::new(),
            [one] => one.clone(),
            [most @ .., last] => format!("{} and {last}", most.join(", ")),
        };

        if !must(&mut r, s.schema == self.url) {
            let text = if s.schema.is_empty() { format!("The sprite names no schema; this one is {}", self.url) } else { format!("The sprite names another schema, {}", s.schema) };
            r.missing.push(Gap { code: "schema".into(), text });
        }
        if let Some(base) = &self.base {
            let first = s.animations.first().map(|a| a.id.as_str());
            if !must(&mut r, first == Some(base)) {
                let text = match first {
                    Some(first) => format!("The first animation is {first}; the base must be {base}"),
                    None => format!("The sprite has no animations; the base must be {base}"),
                };
                r.missing.push(Gap { code: "base".into(), text });
            }
        }

        for rule in &self.views {
            let name = label(&rule.name, &rule.id);
            let Some(v) = s.view(&rule.id) else {
                if rule.must {
                    must(&mut r, false);
                    r.missing.push(Gap { code: format!("view:{}", rule.id), text: format!("No {name} view ({})", rule.id) });
                    // What the view itself would have to hold.
                    r.musts += usize::from(rule.lit) + usize::from(rule.canvas.is_some());
                } else {
                    let text = match &rule.mirror {
                        Some(m) if s.view(m).is_some() => format!("No {name} view ({}): a game shows {m} mirrored", rule.id),
                        Some(_) => continue,
                        None => format!("No {name} view ({})", rule.id),
                    };
                    r.optional.push(Gap { code: format!("view:{}", rule.id), text });
                }
                continue;
            };
            if rule.must {
                must(&mut r, true);
            }
            let view = &s.views[v];
            if rule.lit && !must(&mut r, view.light.is_some()) {
                r.missing.push(Gap { code: format!("light:{}", rule.id), text: format!("The {name} view ({}) has no lighting", rule.id) });
            }
            if let Some((width, height)) = rule.canvas
                && !must(&mut r, (view.width, view.height) == (width, height))
            {
                r.missing.push(Gap { code: format!("canvas:{}", rule.id), text: format!("The {name} view ({}) is {} × {}; it must be {width} × {height}", rule.id, view.width, view.height) });
            }
        }
        if !self.other_views {
            for v in &s.views {
                if !self.views.iter().any(|rule| rule.id == v.id) {
                    must(&mut r, false);
                    r.missing.push(Gap { code: format!("view:+{}", v.id), text: format!("The view {} is not one of the schema's", v.id) });
                }
            }
        }

        // The picture every animation starts and ends on, per view.
        let base = s.animations.first();
        let rest: Vec<Option<Frame>> = (0..s.views.len()).map(|v| base.filter(|b| b.views[v].is_some()).map(|_| picture(s, v, 0, 0.0, &[]))).collect();
        // Faults found view by view, said once per animation: code, the
        // sentence up to the views, and the views.
        let mut faults: Vec<(String, String, Vec<String>)> = Vec::new();
        let mut fault = |code: String, lead: String, view: &str| match faults.iter_mut().find(|f| f.0 == code) {
            Some(f) => f.2.push(view.to_owned()),
            None => faults.push((code, lead, vec![view.to_owned()])),
        };
        // Motions with a fault, as (animation, view).
        let mut bad: Vec<(usize, usize)> = Vec::new();
        for (index, a) in s.animations.iter().enumerate() {
            let rule = self.animations.iter().find(|rule| rule.id == a.id);
            let name = rule.map_or_else(|| label(&a.name, &a.id), |rule| label(&rule.name, &rule.id));
            for (v, motion) in a.views.iter().enumerate() {
                let Some(m) = motion else { continue };
                let view = s.views[v].id.as_str();
                let mut good = true;
                if let Some(rule) = rule {
                    if !rule.shapes.is_empty() && !rule.shapes.contains(&Shape::of(m)) {
                        good = false;
                        let wanted: Vec<String> = rule.shapes.iter().map(|s| s.says().to_owned()).collect();
                        fault(format!("loop:{}", a.id), format!("{name} must {}", wanted.join(", or ")), view);
                    }
                    for cue in &rule.cues {
                        if !m.cues.iter().any(|c| c.name == *cue) {
                            good = false;
                            fault(format!("cue:{}:{cue}", a.id), format!("{name} has no {cue} cue"), view);
                        }
                    }
                }
                if let Some(allowed) = self.rest.filter(|_| index > 0 && rule.and_then(|rule| rule.rest).unwrap_or(true))
                    && let Some(rest) = &rest[v]
                {
                    let base = label(&s.animations[0].name, &s.animations[0].id);
                    if apart(rest, &picture(s, v, index, 0.0, &[])) > allowed {
                        good = false;
                        fault(format!("start:{}", a.id), format!("{name} does not start in the pose of {base}'s first tick"), view);
                    }
                    // A loop that runs to the motion's end never plays a last tick of its own.
                    let ends = m.r#loop.is_none_or(|l| l.to < m.length);
                    if ends && apart(rest, &picture(s, v, index, f64::from(m.length - 1), &[])) > allowed {
                        good = false;
                        fault(format!("end:{}", a.id), format!("{name} does not end in the pose of {base}'s first tick"), view);
                    }
                }
                // A motion the schema asks for is counted below.
                let asked = rule.is_some_and(|rule| rule.views.iter().any(|p| matches(p, view)));
                if !asked {
                    must(&mut r, good);
                } else if !good {
                    bad.push((index, v));
                }
            }
        }

        for rule in &self.animations {
            let name = label(&rule.name, &rule.id);
            let index = s.animation(&rule.id);
            let a = index.map(|i| &s.animations[i]);
            let mut lacking = Vec::new();
            for view in self.views.iter().filter(|v| rule.views.iter().any(|p| matches(p, &v.id))) {
                match s.view(&view.id) {
                    // The missing view is the gap; what it would hold still counts.
                    None => r.musts += usize::from(view.must),
                    Some(v) => {
                        let has = a.is_some_and(|a| a.views[v].is_some());
                        if !must(&mut r, has && !index.is_some_and(|i| bad.contains(&(i, v)))) && !has {
                            lacking.push(view.id.clone());
                        }
                    }
                }
            }
            if !lacking.is_empty() {
                let text = if a.is_none() { format!("No {name} animation ({})", rule.id) } else { format!("{name} is missing in {}", join(&lacking)) };
                r.missing.push(Gap { code: format!("animation:{}", rule.id), text });
            } else if a.is_none() && rule.views.is_empty() {
                let instead = match &rule.fallback {
                    Some(f) => format!("a game plays {}", self.animations.iter().find(|o| o.id == *f).map_or(f.clone(), |o| label(&o.name, &o.id))),
                    None => "a game plays nothing for it".to_owned(),
                };
                r.optional.push(Gap { code: format!("animation:{}", rule.id), text: format!("No {name} animation ({}): {instead}", rule.id) });
            }
            if let Some(a) = a {
                let motions: Vec<(&str, &Motion)> = rule.together.iter().filter_map(|id| Some((id.as_str(), a.views[s.view(id)?].as_ref()?))).collect();
                if let [(first_view, first), others @ ..] = motions.as_slice() {
                    let differ: Vec<String> = others.iter().filter(|(_, m)| (m.length, m.r#loop, &m.cues) != (first.length, first.r#loop, &first.cues)).map(|(id, _)| (*id).to_owned()).collect();
                    if !others.is_empty() && !must(&mut r, differ.is_empty()) {
                        r.missing.push(Gap { code: format!("together:{}", rule.id), text: format!("{name} must have the same length, loop and cues in {first_view} and {}", join(&differ)) });
                    }
                }
            }
        }
        for (code, lead, views) in faults {
            r.missing.push(Gap { code, text: format!("{lead} in {}", join(&views)) });
        }

        for dial in &self.dials {
            for choice in &dial.choices {
                let name = label(&choice.name, &choice.look);
                let has = s.variant(&choice.look).is_some();
                if choice.must {
                    if !must(&mut r, has) {
                        r.missing.push(Gap { code: format!("look:{}", choice.look), text: format!("No {name} look ({})", choice.look) });
                    }
                } else if !has {
                    r.optional.push(Gap { code: format!("look:{}", choice.look), text: format!("No {name} look ({}): the plain one shows", choice.look) });
                }
            }
        }
        r
    }
}
