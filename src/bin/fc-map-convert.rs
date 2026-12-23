//! Standalone offline CLI for converting source maps into First Contact's
//! versioned `.map.json` format (Issue #56).

#[path = "../glb.rs"]
mod glb;
#[path = "../ktx2_enc.rs"]
mod ktx2_enc;
#[path = "../gr1_map.rs"]
mod gr1_map;
#[allow(dead_code)]
#[path = "../injury.rs"]
mod injury;
#[path = "../rsb.rs"]
mod rsb;
#[allow(dead_code)]
#[path = "../sim.rs"]
mod sim;
#[path = "../map_convert.rs"]
mod map_convert;

use map_convert::{ConvertOptions, add_minimap, convert, inspect_source, parse_level};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
fc-map-convert — offline map converter for First Contact (schema v2)

USAGE:
    fc-map-convert --input <source-map> --output <destination.map.json> [OPTIONS]
    fc-map-convert --input <source-map> --inspect
    fc-map-convert --add-minimap --input <map.json> [--output <PATH>] [--force] [--dry-run]

OPTIONS:
    -i, --input <PATH>           Source map file (.map, .env, or synthetic .json)
    -o, --output <PATH>          Destination .map.json file path
        --mission <PATH>         Optional GR1 .mis companion file for spawn zones
        --textures-out <DIR>     Decode companion GR1 .rsb textures to RGBA .png (or .ktx2 with --ktx2) in DIR
        --ktx2                   Pre-encode converted textures to GPU-compressed KTX2 BC3 with mipmaps (#128)
        --visual-glb-out <PATH>  Export full triangle mesh + embedded textures to a .glb file
        --visual-scene <REL>     Relative asset path stored in MapFile.visual_scene (e.g. maps/castle.glb)
        --id <range|embassy|castle> Override target First Contact level id
        --scale <FLOAT>          Uniform coordinate scale multiplier (default: 1.0)
        --yaw-offset-deg <FLOAT> Rotate map around Y axis in degrees (default: 0.0)
        --material-override <PAT=CAT> Override physical material for matching texture/object (grass|dirt|stone|wood|metal|glass)
        --no-minimap             Do not bake a minimap chart into the output
        --add-minimap            Bake a minimap into an existing .map.json (in place unless --output)
        --force                  Allow overwriting an existing --output file or minimap
        --dry-run                Convert and validate against #34 without writing output
        --inspect                Inspect source path and companion files without converting
    -h, --help                   Show this help text
";

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Option<ConvertOptions>, String> {
    let mut opts = ConvertOptions::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "-i" | "--input" => {
                let val = iter
                    .next()
                    .ok_or_else(|| format!("missing value for {arg}"))?;
                opts.input = PathBuf::from(val);
            }
            "-o" | "--output" => {
                let val = iter
                    .next()
                    .ok_or_else(|| format!("missing value for {arg}"))?;
                opts.output = Some(PathBuf::from(val));
            }
            "--mission" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --mission".to_owned())?;
                opts.mission = Some(PathBuf::from(val));
            }
            "--textures-out" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --textures-out".to_owned())?;
                opts.textures_out = Some(PathBuf::from(val));
            }
            "--visual-glb-out" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --visual-glb-out".to_owned())?;
                opts.visual_glb_out = Some(PathBuf::from(val));
            }
            "--visual-scene" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --visual-scene".to_owned())?;
                opts.visual_scene = Some(val);
            }
            "--id" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --id".to_owned())?;
                opts.level_override = Some(parse_level(&val)?);
            }
            "--scale" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --scale".to_owned())?;
                opts.scale = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid --scale '{val}'"))?;
            }
            "--yaw-offset-deg" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --yaw-offset-deg".to_owned())?;
                opts.yaw_offset_deg = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid --yaw-offset-deg '{val}'"))?;
            }
            "--material-override" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --material-override".to_owned())?;
                let (pat, cat) = val.split_once('=').ok_or_else(|| {
                    format!("expected PATTERN=CATEGORY for --material-override, got '{val}'")
                })?;
                if sim::maps::intern_physical_surface(cat).is_none() {
                    return Err(format!(
                        "invalid physical material '{cat}' (expected grass|dirt|stone|wood|metal|glass)"
                    ));
                }
                opts.material_overrides
                    .push((pat.to_owned(), cat.to_owned()));
            }
            "--ktx2" => opts.ktx2 = true,
            "--no-minimap" => opts.minimap = false,
            "--add-minimap" => opts.add_minimap = true,
            "--force" => opts.force = true,
            "--dry-run" => opts.dry_run = true,
            "--inspect" => opts.inspect = true,
            other => return Err(format!("unknown argument '{other}' (try --help)")),
        }
    }
    if opts.input.as_os_str().is_empty() {
        return Err("missing required --input <source-map> (try --help)".to_owned());
    }
    Ok(Some(opts))
}

fn main() -> ExitCode {
    let opts = match parse_args(std::env::args().skip(1)) {
        Ok(Some(opts)) => opts,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };

    if opts.inspect {
        match inspect_source(&opts.input) {
            Ok(report) => {
                println!("source: {}", report.source_path.display());
                println!("kind: {:?}", report.kind);
                if !report.companions_found.is_empty() {
                    println!("companions: {}", report.companions_found.join(", "));
                }
                if !report.missing_assets.is_empty() {
                    println!("missing_assets: {}", report.missing_assets.join(", "));
                }
                for note in &report.notes {
                    println!("note: {note}");
                }
                return ExitCode::SUCCESS;
            }
            Err(err) => {
                eprintln!("inspect failed: {err}");
                return ExitCode::from(1);
            }
        }
    }

    if opts.add_minimap {
        return match add_minimap(&opts) {
            Ok(r) => {
                println!(
                    "{} minimap for '{}' revision {} ({}x{} cells over {:.0}x{:.0} m from ({:.1}, {:.1}); ground {}, low {}, tree {}, structure {}){}",
                    if r.replaced { "replaced" } else { "added" },
                    r.id,
                    r.revision_short,
                    r.cols,
                    r.rows,
                    r.span[0],
                    r.span[1],
                    r.min[0],
                    r.min[1],
                    r.cells[0],
                    r.cells[1],
                    r.cells[2],
                    r.cells[3],
                    if r.wrote_output { "" } else { " [dry-run]" }
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("add-minimap failed: {err}");
                ExitCode::from(1)
            }
        };
    }

    match convert(&opts) {
        Ok(report) => {
            println!(
                "converted {:?} revision {} ({} spawns, {} solids, {} scenery, {} textures){}",
                report.level,
                report.revision_short,
                report.spawns,
                report.solids,
                report.scenery,
                report.textures_converted,
                if report.wrote_output { "" } else { " [dry-run]" }
            );
            for w in &report.warnings {
                eprintln!("warning: {w}");
            }
            for u in &report.unsupported {
                eprintln!("unsupported: {u}");
            }
            if !report.unknown_materials.is_empty() {
                eprintln!(
                    "unknown_materials ({}): {}",
                    report.unknown_materials.len(),
                    report.unknown_materials.join(", ")
                );
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("conversion failed: {err}");
            ExitCode::from(1)
        }
    }
}
