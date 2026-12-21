//! **A solid in numbers** (the formula sessions' feedback, item 11):
//! mode D's walk at chosen points, on the CPU, for checking a solid
//! against a model -- records (`export --records`) are mode A's alone.
//! The points are a list, or a plane sampled on a grid; the answer a
//! table, one row a point: its position, the estimate, the steps taken,
//! whether `escaped` ended the walk, and the state by field. The CLI's
//! `solid-samples` writes it as CSV; pyfae's `Engine.solid_samples`
//! returns it as arrays. The walk is `escape::custom::solid_samples`.

use crate::lang::interp::SolidSample;

/// Points from text: one `x y z` a line, the numbers apart by spaces,
/// tabs or commas; blank lines and lines starting with `#` skipped.
pub fn parse_points(text: &str) -> Result<Vec<[f64; 3]>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let nums: Vec<f64> = line
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<f64>().map_err(|_| format!("line {}: `{s}` is not a number", n + 1)))
            .collect::<Result<_, _>>()?;
        match nums[..] {
            [x, y, z] => out.push([x, y, z]),
            _ => return Err(format!("line {}: a point is three numbers, x y z; this has {}", n + 1, nums.len())),
        }
    }
    Ok(out)
}

/// A plane's points: `origin + u (i / (width - 1)) + v (j / (height - 1))`,
/// row by row (`j` outer), `spec` the three vectors as
/// `ox,oy,oz;ux,uy,uz;vx,vy,vz` -- `u` and `v` the plane's two edges.
/// A grid of one across a side samples the origin's edge alone.
pub fn plane_points(spec: &str, width: u32, height: u32) -> Result<Vec<[f64; 3]>, String> {
    let vectors: Vec<[f64; 3]> = spec
        .split(';')
        .map(|v| {
            let n: Vec<f64> = v.split(',').map(|s| s.trim().parse::<f64>()).collect::<Result<_, _>>().map_err(|_| format!("`{v}` is not three numbers"))?;
            <[f64; 3]>::try_from(n).map_err(|_| format!("`{v}` is not three numbers"))
        })
        .collect::<Result<_, _>>()?;
    let [o, u, v] = <[[f64; 3]; 3]>::try_from(vectors).map_err(|_| "a plane is `origin;u;v`, three vectors of three numbers".to_string())?;
    if width == 0 || height == 0 {
        return Err("the grid is at least 1 x 1".into());
    }
    let t = |k: u32, n: u32| if n > 1 { f64::from(k) / f64::from(n - 1) } else { 0.0 };
    let mut out = Vec::with_capacity((width * height) as usize);
    for j in 0..height {
        for i in 0..width {
            let (a, b) = (t(i, width), t(j, height));
            out.push([0, 1, 2].map(|k| o[k] + u[k] * a + v[k] * b));
        }
    }
    Ok(out)
}

/// The table's columns: the position, the estimate, the steps, whether
/// the walk escaped, then the state's fields (the same at every point).
pub fn columns(samples: &[SolidSample]) -> Vec<String> {
    let mut c: Vec<String> = ["x", "y", "z", "distance", "passes", "escaped"].map(String::from).to_vec();
    if let Some(s) = samples.first() {
        c.extend(s.state.iter().map(|(n, _)| format!("s.{n}")));
    }
    c
}

/// One row a point, as [`columns`] names them.
pub fn rows(points: &[[f64; 3]], samples: &[SolidSample]) -> Vec<Vec<f64>> {
    points
        .iter()
        .zip(samples)
        .map(|(p, s)| {
            let mut r = vec![p[0], p[1], p[2], s.distance, f64::from(s.passes), if s.escaped { 1.0 } else { 0.0 }];
            r.extend(s.state.iter().map(|(_, v)| *v));
            r
        })
        .collect()
}

/// The table as CSV: a header, then a row a point, each number as Rust
/// prints an f64 (its shortest exact form).
pub fn csv(points: &[[f64; 3]], samples: &[SolidSample]) -> String {
    let mut out = columns(samples).join(",");
    out.push('\n');
    for r in rows(points, samples) {
        out.push_str(&r.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

/// The CLI's `solid-samples`: the config at `input` (a `.fae`), its
/// solid at the points of `points` (a file) or of `plane` on a `grid`
/// (`WxH`), the table to `output` as CSV ("-" for stdout).
#[cfg(not(target_arch = "wasm32"))]
pub fn run(input: &str, output: &str, points: Option<&str>, plane: Option<&str>, grid: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
    let config = crate::config::FractalConfig::from_json(&text).map_err(|e| format!("{input}: {e}"))?;
    let pts = match (points, plane) {
        (Some(f), None) => parse_points(&std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?)?,
        (None, Some(spec)) => {
            let (w, h) = grid.split_once(['x', 'X']).ok_or_else(|| format!("`{grid}` is not WxH"))?;
            let (w, h) = (w.trim().parse::<u32>().map_err(|_| format!("`{grid}` is not WxH"))?, h.trim().parse::<u32>().map_err(|_| format!("`{grid}` is not WxH"))?);
            plane_points(spec, w, h)?
        }
        _ => return Err("give the points: --points FILE, or --plane ORIGIN;U;V with --grid WxH".into()),
    };
    let samples = crate::escape::custom::solid_samples(&config.escape, &pts)?;
    let table = csv(&pts, &samples);
    if output == "-" {
        print!("{table}");
    } else {
        std::fs::write(output, table).map_err(|e| format!("{output}: {e}"))?;
        eprintln!("{} points of `{}` to {output}", pts.len(), config.escape.formula);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_and_planes_read_as_written() {
        assert_eq!(parse_points("# x y z\n1 2 3\n\n4,5,6\n-1\t0.5\t2e-3\n").unwrap(), vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [-1.0, 0.5, 0.002]]);
        assert!(parse_points("1 2\n").unwrap_err().contains("line 1"));
        let p = plane_points("0,0,1;2,0,0;0,4,0", 3, 2).unwrap();
        assert_eq!(p, vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [2.0, 0.0, 1.0], [0.0, 4.0, 1.0], [1.0, 4.0, 1.0], [2.0, 4.0, 1.0]]);
        assert!(plane_points("0,0;1,0,0;0,1,0", 2, 2).is_err());
    }

    #[test]
    fn the_table_names_its_columns() {
        let s = SolidSample { distance: 0.25, passes: 3, escaped: true, state: vec![("z.x".into(), 1.5), ("dr".into(), 2.0)] };
        let t = csv(&[[1.0, 2.0, 3.0]], &[s]);
        assert_eq!(t, "x,y,z,distance,passes,escaped,s.z.x,s.dr\n1.0,2.0,3.0,0.25,3.0,1.0,1.5,2.0\n");
    }
}
