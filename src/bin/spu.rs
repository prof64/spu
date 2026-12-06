//! Command-line tool: inspect, check and draw `.spu` files.
use anyhow::{Context, Result, bail, ensure};
use spu::{
    binary,
    picture::{Frame, picture},
    schema::Schema,
    sprite::Sprite,
};

const USAGE: &str = "\
spu info <file>
spu validate <file>...
spu check <file>... [--schema FILE]... [--json]
        what each sprite has and lacks of what its schema asks. A schema not
        given as a file is fetched from the address the sprite names (with curl)
spu render <file> <out.png> [--view ID] [--animation ID] [--tick N] [--variant ID]...
spu animate <file> <out.png> [--view ID] [--animation ID] [--variant ID]... [--step N]
        an animated PNG that plays the animation through once (its way in, one lap
        of its loop, its way out) and starts again, drawn every N ticks";

fn open(path: &str) -> Result<Sprite> {
    binary::read(&std::fs::read(path).with_context(|| format!("Cannot read {path}"))?).with_context(|| path.to_owned())
}

/// The schema at `url`, which must say that is its address.
fn fetch(url: &str) -> Result<Schema> {
    ensure!(url.starts_with("https://") || url.starts_with("http://"), "Cannot fetch the schema {url}: give its file with --schema");
    let got = std::process::Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location", "--max-time", "30", "--", url])
        .output()
        .context("Fetching a schema needs the curl command; or give its file with --schema")?;
    ensure!(got.status.success(), "Cannot fetch the schema {url}: {}", String::from_utf8_lossy(&got.stderr).trim());
    let schema = Schema::read(&got.stdout).with_context(|| url.to_owned())?;
    ensure!(schema.url == url, "The document at {url} says it is the schema {}", schema.url);
    Ok(schema)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    match (args.first().map(String::as_str), rest.as_slice()) {
        (Some("info"), [path]) => {
            let s = open(path)?;
            println!("{}", s.name);
            if !s.author.is_empty() {
                println!("by {}", s.author);
            }
            println!("version {}, {} ticks per second", s.version, s.ticks_per_second);
            if !s.schema.is_empty() {
                println!("schema {}", s.schema);
            }
            println!("{} parts, {} drawings, {} palettes of {} colors, {} materials", s.parts.len(), s.drawings.len(), s.palettes.len(), s.palettes[0].colors.len(), s.materials.len());
            for v in &s.variants {
                println!("variant {} ({})", v.id, v.name);
            }
            for (i, v) in s.views.iter().enumerate() {
                let drawings = s.drawings.iter().filter(|d| d.places[i].is_some()).count();
                println!("view {} ({}): {} parts, {} drawings, sheet {}x{}{}", v.id, v.name, v.parts.len(), drawings, v.color.width, v.color.height, if v.light.is_some() { ", lit" } else { "" });
                for a in &s.animations {
                    if let Some(m) = &a.views[i] {
                        let repeat = m.r#loop.map_or(String::new(), |l| format!(", loop from {} to {}", l.from, l.to));
                        let cues: Vec<String> = m.cues.iter().map(|c| format!("{} at {}", c.name, c.tick)).collect();
                        let cues = if cues.is_empty() { String::new() } else { format!(", cues: {}", cues.join(", ")) };
                        println!("  animation {} ({}): {} ticks{repeat}{cues}", a.id, a.name, m.length);
                    }
                }
            }
            if !s.extras.is_empty() {
                println!("{} extras, {} bytes", s.extras.len(), s.extras.iter().map(|e| e.bytes.len()).sum::<usize>());
            }
        }
        (Some("validate"), paths) if !paths.is_empty() => {
            let mut failed = 0;
            for path in paths {
                match open(path) {
                    Ok(_) => println!("ok       {path}"),
                    Err(e) => {
                        failed += 1;
                        println!("INVALID  {path}: {e:#}");
                    }
                }
            }
            if failed > 0 {
                bail!("{failed} invalid");
            }
        }
        (Some("check"), rest) if !rest.is_empty() => {
            let (mut paths, mut schemas, mut as_json) = (Vec::new(), Vec::new(), false);
            let mut rest = rest.iter();
            while let Some(&arg) = rest.next() {
                match arg {
                    "--json" => as_json = true,
                    "--schema" => {
                        let path = rest.next().context(USAGE)?;
                        schemas.push(Schema::read(&std::fs::read(path).with_context(|| format!("Cannot read {path}"))?).with_context(|| (*path).to_owned())?);
                    }
                    _ => paths.push(arg),
                }
            }
            // With one schema given, every sprite is checked against it, whatever it names.
            let only = (schemas.len() == 1).then(|| schemas[0].url.clone());
            let (mut reports, mut failed) = (Vec::new(), 0);
            for path in paths {
                let s = open(path)?;
                let url = only.clone().unwrap_or_else(|| s.schema.clone());
                ensure!(!url.is_empty(), "{path} names no schema: give one with --schema");
                if !schemas.iter().any(|schema| schema.url == url) {
                    schemas.push(fetch(&url)?);
                }
                let schema = schemas.iter().find(|schema| schema.url == url).unwrap();
                let report = schema.check(&s);
                failed += usize::from(!report.follows());
                if as_json {
                    let mut entry = report.json();
                    entry["file"] = path.into();
                    entry["schema"] = url.into();
                    reports.push(entry);
                    continue;
                }
                let had = format!("{} of {}", report.met, report.musts);
                println!("{} {path}: {had} ({})", if report.follows() { "follows " } else { "GAPS    " }, if schema.name.is_empty() { &schema.url } else { &schema.name });
                for gap in &report.missing {
                    println!("    {}", gap.text);
                }
                for gap in &report.optional {
                    println!("    (may add) {}", gap.text);
                }
            }
            if as_json {
                println!("{}", serde_json::to_string_pretty(&reports)?);
            } else if failed > 0 {
                bail!("{failed} with gaps");
            }
        }
        (Some(mode @ ("render" | "animate")), [path, output, options @ ..]) => {
            let s = open(path)?;
            let (mut view, mut animation, mut tick, mut variants) = (0, None, 0.0, Vec::new());
            let mut step = 1u16;
            for pair in options.chunks(2) {
                match pair {
                    ["--view", v] => view = s.view(v).with_context(|| format!("No view {v}"))?,
                    ["--animation", v] => animation = Some(s.animation(v).with_context(|| format!("No animation {v}"))?),
                    ["--tick", v] => tick = v.parse()?,
                    ["--step", v] => step = v.parse::<u16>()?.max(1),
                    ["--variant", v] => variants.push(s.variant(v).with_context(|| format!("No variant {v}"))?),
                    _ => bail!("{USAGE}"),
                }
            }
            // By default, the first animation this view has.
            let animation = match animation {
                Some(a) => a,
                None => s.animations.iter().position(|a| a.views[view].is_some()).context("This view has no animation")?,
            };
            if mode == "render" {
                std::fs::write(output, picture(&s, view, animation, tick, &variants).png()?)?;
                return Ok(());
            }
            let motion = s.animations[animation].views[view].as_ref().context("This view does not have that animation")?;
            // Played through once: let go at its first tick, a motion plays
            // its way in, one lap of its loop and its way out.
            let ticks: Vec<u32> = (0..).map_while(|played| motion.tick_after(played, Some(0))).take(6000).collect();
            // One frame per run of identical ticks.
            let mut frames: Vec<(Frame, u16)> = Vec::new();
            for run in ticks.chunks(step.into()) {
                let shown = run.len() as u16;
                let frame = picture(&s, view, animation, f64::from(run[0]), &variants);
                match frames.last_mut() {
                    Some((last, ticks)) if *last == frame && *ticks < u16::MAX - shown => *ticks += shown,
                    _ => frames.push((frame, shown)),
                }
            }
            let rate = s.ticks_per_second.round().clamp(1.0, 1000.0) as u16;
            std::fs::write(output, Frame::apng(&frames, rate)?)?;
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
