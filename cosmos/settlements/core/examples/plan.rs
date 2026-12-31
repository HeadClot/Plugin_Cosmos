//! Draws a settlement from above, to look at what is generated:
//! `cargo run -p cosmos_settlement --example plan -- port_veyra.settlement > plan.svg`

use std::fmt::Write;

use cosmos_settlement::shape::{Footprint, Point, bounds};
use cosmos_settlement::{buildings, from_text, preset};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("Name a .settlement file.")?;
    let plan = from_text(&std::fs::read_to_string(path)?)?.settlement;
    // Forward is up.
    let line = |points: &[Point]| -> String {
        let all = points.iter().map(|[x, y]| format!("{x},{} ", -y));
        all.collect()
    };
    let mut out = String::new();
    for it in &plan.districts {
        let points = line(&it.outline);
        writeln!(out, "<polygon points='{points}' fill='#26323a'/>")?;
    }
    for it in &plan.roads {
        let (points, width) = (line(&it.points), it.width);
        writeln!(
            out,
            "<polyline points='{points}' fill='none' stroke='#6b6f76' stroke-width='{width}'/>"
        )?;
    }
    // The bright edge is the front.
    let mut stand = |at, turn, [width, depth, height]: [f64; 3], color: &str| {
        let corners = Footprint::new(at, turn, [width, depth]).corners;
        let light = 0.45 + (height / 60.0).min(0.55);
        let (all, front) = (line(&corners), line(&corners[2..]));
        writeln!(
            out,
            "<polygon points='{all}' fill='{color}' fill-opacity='{light}'/>\
             <polyline points='{front}' stroke='white' stroke-width='1'/>"
        )
    };
    for it in buildings(&plan, None) {
        let color = match it.preset {
            "house" | "block" => "#e8b46a",
            "shop" | "office" => "#6ab7e8",
            "barracks" | "tower" => "#d9705f",
            _ => "#a6b36a",
        };
        stand(it.at, it.turn, it.size, color)?;
    }
    for it in &plan.kept {
        stand(it.at, it.turn, it.size, "#ffffff")?;
    }
    for it in &plan.things {
        let size = it.size.or(preset(&it.preset).map(|it| it.size));
        stand(it.at, it.turn, size.unwrap_or_default(), "#b58ae0")?;
    }
    let points = plan.districts.iter().flat_map(|it| &it.outline);
    let points = points.chain(plan.roads.iter().flat_map(|it| &it.points));
    let things = plan.things.iter().map(|it| it.at);
    let [low, high] = bounds(points.copied().chain(things)).unwrap_or_default();
    let (x, y) = (low[0] - 60.0, -high[1] - 60.0);
    let (wide, tall) = (high[0] - low[0] + 120.0, high[1] - low[1] + 120.0);
    println!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{x} {y} {wide} {tall}'>\
         <rect x='{x}' y='{y}' width='{wide}' height='{tall}' fill='#12181c'/>\n{out}</svg>"
    );
    Ok(())
}
