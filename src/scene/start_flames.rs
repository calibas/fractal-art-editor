//! The random flames the app begins with, and draws from
//! (docs/archive/projects/easier-start.md, section 6).
//!
//! The first picture of a session is one of about 200 flames checked
//! beforehand ([`FLAMES`], `assets/start/flames.json`): a shipped generator
//! and a seed, which always give the same flame, and the view it was framed
//! in -- so it costs a script's run and is never a speck. Any after it is
//! [`random`]: a generator at a seed nobody has looked at, which the caller
//! screens (`scene::screening`).

use crate::config::FractalConfig;
use crate::script::{library::EMBEDDED, ScriptHost};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// The generators drawn from, and how often: by how many different
/// pictures each has in it.
const GENERATORS: [(&str, u32); 4] = [("basic_random", 7), ("mandala", 5), ("grand_julian", 5), ("gnarls", 2)];

/// A checked flame: the generator, the seed, the view (pan and zoom).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Checked(String, u64, f64, f64, f32);

/// The list, and the generators it was made with: one edited gives other
/// flames at the same seeds, which nobody checked.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Flames {
    scripts: std::collections::BTreeMap<String, String>,
    flames: Vec<Checked>,
}

static FLAMES: LazyLock<Flames> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../assets/start/flames.json")).unwrap_or_else(|e| {
        log::error!("the checked flames did not parse: {e}");
        Flames::default()
    })
});

/// A shipped script's source: the one compiled in, so a copy the user
/// edited does not change what the app begins with.
fn source(id: &str) -> Option<&'static str> {
    EMBEDDED.iter().find(|(n, _)| n.strip_suffix(".rhai") == Some(id)).map(|(_, s)| *s)
}

/// The host the scripts run on: the app's palettes and the shipped scripts.
fn host() -> ScriptHost {
    let palettes = crate::scene::palette::global_palette_library().read().map(|l| l.iter().cloned().collect()).unwrap_or_default();
    ScriptHost::with_palettes(palettes).with_scripts(EMBEDDED.iter().map(|(n, s)| (n.trim_end_matches(".rhai").to_string(), s.to_string())).collect())
}

/// What the shipped generator `id` makes at `seed`.
pub fn generated(id: &str, seed: u64) -> Option<FractalConfig> {
    run(id, seed, &FractalConfig::default())
}

/// `config` through the shipped Mutate at `seed`.
pub fn mutated(config: &FractalConfig, seed: u64) -> Option<FractalConfig> {
    let mut c = run("mutate", seed, config)?;
    c.flame.name = config.flame.name.clone();
    Some(c)
}

fn run(id: &str, seed: u64, base: &FractalConfig) -> Option<FractalConfig> {
    match host().run(source(id)?, base, seed, Default::default()) {
        Ok(outcome) => Some(outcome.config),
        Err(e) => {
            log::error!("the shipped script {id} failed at seed {seed}: {e}");
            None
        }
    }
}

/// The checked flame `pick` names (any number: it wraps round the list).
pub fn checked(pick: u64) -> Option<FractalConfig> {
    let list = &FLAMES.flames;
    let Checked(id, seed, x, y, zoom) = list.get((pick % list.len().max(1) as u64) as usize)?;
    let mut c = generated(id, *seed)?;
    (c.pan_x, c.pan_y, c.zoom) = (*x, *y, *zoom);
    Some(c)
}

/// A random flame, not looked at: `pick` chooses the generator and its
/// seed.
pub fn random(pick: u64) -> Option<FractalConfig> {
    let total: u32 = GENERATORS.iter().map(|(_, w)| w).sum();
    let mut at = (pick % total as u64) as u32;
    let (id, _) = GENERATORS.iter().find(|(_, w)| match at.checked_sub(*w) {
        Some(rest) => {
            at = rest;
            false
        }
        None => true,
    })?;
    // Seeds a person can type.
    generated(id, (pick / total as u64) % 1_000_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A generator's fingerprint, the same whatever the checkout's line
    /// endings.
    fn fingerprint(id: &str) -> String {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in source(id).expect("a shipped script").bytes().filter(|b| *b != b'\r') {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }

    /// The list was made with the generators as they are, and each of its
    /// flames is a flame. A generator edited: make the list again,
    /// `cargo test --release --lib -- --ignored write_the_checked_flames`
    /// (a GPU, about a minute), and look at `output/start/checked/`.
    #[test]
    fn the_checked_flames_are_current() {
        assert!(FLAMES.flames.len() >= 190, "{} flames", FLAMES.flames.len());
        for (id, _) in GENERATORS {
            assert_eq!(FLAMES.scripts.get(id), Some(&fingerprint(id)), "{id} changed since its flames were checked: make the list again (see this test)");
        }
        let distinct: std::collections::HashSet<_> = FLAMES.flames.iter().map(|f| (&f.0, f.1)).collect();
        assert_eq!(distinct.len(), FLAMES.flames.len());
        for i in (0..FLAMES.flames.len() as u64).step_by(23) {
            let c = checked(i).expect("runs");
            assert!(!c.flame.transforms.is_empty() && c.zoom > 0.0);
        }
    }

    /// Every generator is drawn, the same number always giving the same
    /// flame.
    #[test]
    fn a_random_flame_draws_every_generator() {
        let total: u64 = GENERATORS.iter().map(|(_, w)| *w as u64).sum();
        let shapes = |c: &FractalConfig| serde_json::to_string(&c.flame.transforms.iter().map(|t| (t.a, t.e, t.weight)).collect::<Vec<_>>()).unwrap();
        let mut seen = std::collections::HashSet::new();
        for pick in 0..total {
            seen.insert(shapes(&random(pick).expect("runs")));
        }
        assert_eq!(seen.len(), GENERATORS.len(), "seed 0 of each");
        assert_eq!(shapes(&random(12_345).unwrap()), shapes(&random(12_345).unwrap()));
    }

    /// Mutating changes the flame and keeps its name.
    #[test]
    fn mutating_keeps_the_name() {
        let mut base = generated("basic_random", 1).unwrap();
        base.flame.name = "Mine".into();
        let after = mutated(&base, 5).expect("runs");
        assert_eq!(after.flame.name, "Mine");
        assert_ne!(after.flame.transforms[0].a, base.flame.transforms[0].a);
    }

    /// Makes `assets/start/flames.json`: each generator's seeds from 1 up,
    /// framed and screened, until it has its share of 200; the pictures
    /// into `output/start/checked/`, to look at.
    #[cfg(feature = "terrain")]
    #[test]
    #[ignore = "writes assets/start/flames.json; needs a GPU"]
    fn write_the_checked_flames() {
        use crate::scene::screening::{settle, View};
        let (device, queue) = crate::escape::terrain::gpu_tests::device().expect("gpu");
        let dir = std::path::Path::new("output/start/checked");
        std::fs::create_dir_all(dir).unwrap();
        // Seeds the screening passes and an eye does not.
        const REFUSED: &[(&str, u64)] = &[
            // Scattered, or cut off square.
            ("basic_random", 46),
            ("basic_random", 73),
            ("gnarls", 8),
            ("gnarls", 21),
            ("gnarls", 29),
            ("gnarls", 37),
            ("grand_julian", 55),
            ("grand_julian", 56),
            ("grand_julian", 63),
        ];
        let total: u32 = GENERATORS.iter().map(|(_, w)| w).sum();
        let mut out = Flames::default();
        for (id, weight) in GENERATORS {
            out.scripts.insert(id.to_string(), fingerprint(id));
            let want = (200 * weight).div_ceil(total) as usize;
            let mut have = 0;
            for seed in 1u64.. {
                if have == want {
                    break;
                }
                if REFUSED.contains(&(id, seed)) {
                    continue;
                }
                let (mut c, look) = pollster::block_on(settle(&device, &queue, generated(id, seed).expect("runs"), View::Frame));
                if !look.is_a_picture() {
                    continue;
                }
                let round = |v: f64| (v * 1e4).round() / 1e4;
                (c.pan_x, c.pan_y, c.zoom) = (round(c.pan_x), round(c.pan_y), round(c.zoom as f64) as f32);
                crate::renderer::render_preview(&device, &queue, &c).save(dir.join(format!("{id}-{seed}.png"))).unwrap();
                out.flames.push(Checked(id.to_string(), seed, c.pan_x, c.pan_y, c.zoom));
                have += 1;
            }
        }
        // A flame a line, for the diff.
        let scripts = serde_json::to_string(&out.scripts).unwrap();
        let lines: Vec<String> = out.flames.iter().map(|f| format!("    {}", serde_json::to_string(f).unwrap())).collect();
        std::fs::write("assets/start/flames.json", format!("{{\n  \"scripts\": {scripts},\n  \"flames\": [\n{}\n  ]\n}}\n", lines.join(",\n"))).unwrap();
        println!("{} flames", out.flames.len());
    }
}
