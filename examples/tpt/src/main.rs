// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `tpt` — the TPT Construction command-line interface.
//!
//! Subcommands:
//!
//! ```text
//! tpt estimate <model.json> --cost-db <rates.csv> --output <estimate.xlsx>
//! tpt serve [--addr <addr>] [--token <secret>]   (build with --features serve)
//! ```
//!
//! The model is the neutral `tpt-c-model` JSON (produced by `tpt-c-ifc` and
//! other parsers). Cost rates come from a CSV cost database. The result is a
//! priced estimate written to `.xlsx`. The `serve` subcommand exposes the
//! takeoff, estimate, and CPM scheduling engines over a thin dependency-free
//! HTTP interface (see `src/serve.rs`).

use std::process::ExitCode;

mod packs_cli;

#[cfg(feature = "serve")]
mod serve;

use tpt_c_cost::CostDatabase;
use tpt_c_estimating::EstimateBuilder;
use tpt_c_model::Project;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        return usage_error();
    };
    let rest = &args[1..];
    match command {
        "help" | "--help" | "-h" => match rest.first().map(String::as_str) {
            Some(topic) => match command_help(topic) {
                Some(text) => {
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("no help for unknown command `{topic}`");
                    usage_error()
                }
            },
            None => {
                print!("{MAIN_HELP}");
                ExitCode::SUCCESS
            }
        },
        // `tpt <command> --help` works for every command.
        _ if rest.iter().any(|a| a == "--help" || a == "-h") => match command_help(command) {
            Some(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            None => usage_error(),
        },
        "estimate" => estimate(rest),
        "qto" => qto(rest),
        "pack" => packs_cli::run(rest),
        #[cfg(feature = "serve")]
        "serve" => serve::run_cli(rest),
        #[cfg(not(feature = "serve"))]
        "serve" => {
            eprintln!("`tpt serve` is not compiled in; rebuild with `--features serve`");
            ExitCode::FAILURE
        }
        other => {
            eprintln!("unknown command `{other}`");
            usage_error()
        }
    }
}

const MAIN_HELP: &str = "tpt — TPT Construction command-line tool

USAGE:
    tpt <COMMAND> [OPTIONS]

COMMANDS:
    estimate    Price a model against a cost database and write an .xlsx estimate
    qto         Run a takeoff rule pack over a model and write rule lines (JSON, CSV, HTML)
    pack        Install, update, pin and remove takeoff rule packs
    serve       Run a small JSON-over-HTTP server (build with --features serve)
    help        Show this help, or `tpt help <COMMAND>` for one command

Run `tpt <COMMAND> --help` for the options of a single command.

INPUT FORMATS:
    Model       Neutral project JSON (tpt-c-model). IFC files are converted to
                this form with the `ifc-import` example.
    Cost DB     CSV with the header: code,title,kind,unit,rate,currency
                (kind: material | labor | equipment | subcontractor)
";

const QTO_HELP: &str = "tpt qto — run the NZ takeoff rules over a model

USAGE:
    tpt qto <MODEL.json> [--openings <OPENINGS.json>] [--format <FMT>] [--output <FILE>]

ARGUMENTS:
    <MODEL.json>            Neutral project model to take off

OPTIONS:
    -O, --openings <FILE>   JSON array of openings: [{\"host\": \"<wall id>\", \"area\": 2.0}]
                            Openings above 1.0 m² are deducted from their host walls.
    -p, --pack <ID|FILE>    Installed pack id, or a pack file (default: tpt/generic-takeoff)
        --packs-dir <DIR>   Pack store directory (see `tpt pack --help`)
    -f, --format <FMT>      json (default), csv, po-csv, or html
    -o, --output <FILE>     Write to FILE instead of standard output

Model-level rules only (EW-01 and EW-02 need elevation grids, so they are not run
here). The standard reference on every line is not yet confirmed.

EXAMPLES:
    tpt qto model.json
    tpt qto model.json --openings openings.json --format csv --output takeoff.csv
";

const ESTIMATE_HELP: &str = "tpt estimate — price a model against a cost database

USAGE:
    tpt estimate <MODEL.json> --cost-db <RATES.csv> --output <ESTIMATE.xlsx>

ARGUMENTS:
    <MODEL.json>            Neutral project model to price

OPTIONS:
    -c, --cost-db <FILE>    Cost database CSV (see `tpt help` for its header)
    -o, --output <FILE>     Workbook to write (an existing file is replaced)
    -h, --help              Show this help

EXAMPLE:
    tpt estimate test-data/golden/sample-model.json         --cost-db test-data/golden/rates.csv --output estimate.xlsx

The command stops with an error if an element's classification has no cost
code in the database, or if a rate's currency differs from the estimate's (USD).
";

const SERVE_HELP: &str = "tpt serve — JSON-over-HTTP server for takeoff, estimate and schedule

USAGE:
    tpt serve [--addr <ADDR>] [--token <SECRET>]

OPTIONS:
    --addr <ADDR>       Listen address (default 127.0.0.1:8090)
    --token <SECRET>    Require `Authorization: Bearer <SECRET>` on API routes
    -h, --help          Show this help

ENDPOINTS:
    GET  /health              liveness check (never authenticated)
    POST /api/v1/takeoff      quantities from a model          (read)
    POST /api/v1/estimate     priced estimate from a model     (write)
    POST /api/v1/schedule     CPM schedule from an activity network (write)

Without --token the API accepts unauthenticated requests, so bind it to
localhost only. The server speaks plain HTTP/1.1 with no TLS.
";

/// Help text for a named command, or `None` if the command is unknown.
fn command_help(command: &str) -> Option<&'static str> {
    match command {
        "estimate" => Some(ESTIMATE_HELP),
        "qto" => Some(QTO_HELP),
        "pack" => Some(packs_cli::help()),
        "serve" => Some(SERVE_HELP),
        _ => None,
    }
}

/// Short error summary, printed to stderr when the invocation is unusable.
fn usage_error() -> ExitCode {
    eprintln!(
        "usage: tpt <estimate|qto|pack|serve|help> [OPTIONS]   (run `tpt --help` for details)"
    );
    ExitCode::FAILURE
}

fn estimate(args: &[String]) -> ExitCode {
    let mut model_path: Option<String> = None;
    let mut cost_db: Option<String> = None;
    let mut output: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--cost-db" | "-c" => {
                i += 1;
                cost_db = args.get(i).cloned();
            }
            "--output" | "-o" => {
                i += 1;
                output = args.get(i).cloned();
            }
            other if !other.starts_with('-') && model_path.is_none() => {
                model_path = Some(other.to_string());
            }
            other => {
                eprintln!("unexpected argument: {other}");
                return usage_error();
            }
        }
        i += 1;
    }

    let model_path = match model_path {
        Some(p) => p,
        None => {
            eprintln!("missing model path");
            return usage_error();
        }
    };
    let cost_db = match cost_db {
        Some(p) => p,
        None => {
            eprintln!("missing --cost-db");
            return usage_error();
        }
    };
    let output = match output {
        Some(p) => p,
        None => {
            eprintln!("missing --output");
            return usage_error();
        }
    };

    let project: Project = match read_json(&model_path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let db: CostDatabase = match read_rates(&cost_db) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let builder = EstimateBuilder::new(format!("Estimate — {}", project.name), "USD")
        .for_project(&project)
        .with_database(db);
    let estimate = match builder.from_project(&project) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("estimate failed: {e}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(e) = tpt_c_xlsx::write_estimate(&output, &estimate) {
        eprintln!("failed to write {output}: {e}");
        return ExitCode::FAILURE;
    }

    match estimate.totals() {
        Ok(t) => println!(
            "Estimate written to {output}: {} line items, subtotal {:.2} {}, total {:.2} {}",
            estimate.line_items.len(),
            t.subtotal.amount(),
            estimate.currency,
            t.total.amount(),
            estimate.currency
        ),
        Err(e) => eprintln!("estimate totals unavailable: {e}"),
    }
    ExitCode::SUCCESS
}

/// One opening as written in the openings file.
#[derive(serde::Deserialize)]
struct OpeningJson {
    host: tpt_c_core::ElementId,
    area: f64,
}

fn qto(args: &[String]) -> ExitCode {
    let mut model_path: Option<String> = None;
    let mut openings_path: Option<String> = None;
    let mut pack_arg: Option<String> = None;
    let mut packs_dir_arg: Option<String> = None;
    let mut format = "json".to_string();
    let mut output: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--openings" | "-O" => {
                i += 1;
                openings_path = args.get(i).cloned();
            }
            "--format" | "-f" => {
                i += 1;
                format = args.get(i).cloned().unwrap_or_default();
            }
            "--pack" | "-p" => {
                i += 1;
                pack_arg = args.get(i).cloned();
            }
            "--packs-dir" => {
                i += 1;
                packs_dir_arg = args.get(i).cloned();
            }
            "--output" | "-o" => {
                i += 1;
                output = args.get(i).cloned();
            }
            other if !other.starts_with('-') && model_path.is_none() => {
                model_path = Some(other.to_string());
            }
            other => {
                eprintln!("unexpected argument: {other}");
                return usage_error();
            }
        }
        i += 1;
    }

    let Some(model_path) = model_path else {
        eprintln!("missing <MODEL.json>");
        return usage_error();
    };
    let project: Project = match read_json(&model_path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let openings: Vec<tpt_c_qto_pack::SampleOpening> = match openings_path {
        None => Vec::new(),
        Some(path) => match std::fs::read_to_string(&path)
            .map_err(|e| format!("read {path}: {e}"))
            .and_then(|s| {
                serde_json::from_str::<Vec<OpeningJson>>(&s)
                    .map_err(|e| format!("parse {path}: {e}"))
            }) {
            Ok(list) => list
                .into_iter()
                .map(|o| tpt_c_qto_pack::SampleOpening {
                    host: o.host,
                    area: o.area,
                })
                .collect(),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        },
    };

    let store =
        tpt_c_qto_pack::store::PackStore::open(packs_cli::packs_dir(packs_dir_arg.as_deref()));
    let pack_name = pack_arg.unwrap_or_else(|| tpt_c_qto_pack::GENERIC_PACK_ID.to_string());
    let pack = match packs_cli::select_pack(&pack_name, &store) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let inputs = tpt_c_qto_pack::Inputs {
        project: &project,
        openings: &openings,
        grids: None,
    };
    let run = match tpt_c_qto_pack::run(&pack, &inputs) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("takeoff failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    for rule in &run.skipped {
        eprintln!("skipped {rule}: needs elevation grids (not available to `tpt qto`)");
    }
    let lines = run.lines;
    let rendered = match format.as_str() {
        "json" => tpt_c_qto_export::to_json_with_provenance(
            &lines,
            &run.pack.id,
            &run.pack.version,
            &run.pack.sha256,
        ),
        "csv" => tpt_c_qto_export::to_csv(&lines),
        "po-csv" => tpt_c_qto_export::po_csv(&lines),
        "html" => tpt_c_qto_export::to_html(&project.name, &lines),
        other => {
            eprintln!("unknown format `{other}`; use json, csv, po-csv or html");
            return usage_error();
        }
    };
    let text = match rendered {
        Ok(t) => t,
        Err(e) => {
            eprintln!("export failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    match output {
        Some(path) => {
            if let Err(e) = std::fs::write(&path, text) {
                eprintln!("failed to write {path}: {e}");
                return ExitCode::FAILURE;
            }
            println!("{} rule lines written to {path}", lines.len());
        }
        None => print!("{text}"),
    }
    ExitCode::SUCCESS
}

fn read_json(path: &str) -> Result<Project, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    serde_json::from_str(&s).map_err(|e| format!("parse {path}: {e}"))
}

fn read_rates(path: &str) -> Result<CostDatabase, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("open {path}: {e}"))?;
    tpt_c_csv::read_cost_database(f).map_err(|e| format!("read rates: {e}"))
}
