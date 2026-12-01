// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `tpt schema`: print the JSON Schema for a file format, so editors can
//! validate hand-written model, takeoff pack and rule set files.

use std::process::ExitCode;

use tpt_c_model::Project;
use tpt_c_qto_pack::PackManifest;
use tpt_c_verify::declarative::DeclarativeRuleSet;

/// Help text for `tpt schema`.
pub fn help() -> &'static str {
    "tpt schema — print the JSON Schema for a tpt file format

USAGE:
    tpt schema <model|pack|rules>

FORMATS:
    model    neutral project JSON (the input to estimate, qto and verify)
    pack     takeoff rule pack manifest (tpt pack install)
    rules    verify rule set (tpt verify, tpt rules install)

The schemas come from the same Rust types the commands parse with. Unknown
fields are rejected, so the schema sets `additionalProperties: false` where
the parser does, and a misspelled key is flagged in the editor.

To use a schema in VS Code, write it to a file and map it in settings.json,
without editing the data file (the parsers reject unknown keys such as
\"$schema\"):

    tpt schema pack > pack.schema.json
    \"json.schemas\": [{ \"fileMatch\": [\"*.pack.json\"], \"url\": \"./pack.schema.json\" }]
"
}

/// Serialize the schema for the named format, or `None` if the format is unknown.
pub(crate) fn schema_json(format: &str) -> Option<String> {
    let text = match format {
        "model" => serde_json::to_string_pretty(&schemars::schema_for!(Project)),
        "pack" => serde_json::to_string_pretty(&schemars::schema_for!(PackManifest)),
        "rules" => serde_json::to_string_pretty(&schemars::schema_for!(DeclarativeRuleSet)),
        _ => return None,
    };
    text.ok()
}

/// Entry point for `tpt schema <FORMAT>`.
pub fn run(args: &[String]) -> ExitCode {
    let [format] = args else {
        eprintln!("usage: tpt schema <model|pack|rules>   (run `tpt schema --help`)");
        return ExitCode::FAILURE;
    };
    match schema_json(format) {
        Some(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("unknown format `{format}`; expected model, pack or rules");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(format: &str) -> serde_json::Value {
        let text = schema_json(format).expect("known format");
        serde_json::from_str(&text).expect("schema is JSON")
    }

    #[test]
    fn each_format_produces_an_object_schema() {
        for format in ["model", "pack", "rules"] {
            let schema = parse(format);
            assert_eq!(schema["type"], "object", "{format}");
            assert!(schema["properties"].is_object(), "{format}");
        }
    }

    #[test]
    fn model_schema_names_the_project_fields() {
        let schema = parse("model");
        assert!(schema["properties"].get("name").is_some());
    }

    #[test]
    fn pack_schema_rejects_unknown_fields() {
        // The parser uses deny_unknown_fields; the schema must say the same.
        let schema = parse("pack");
        assert_eq!(
            schema["additionalProperties"],
            serde_json::Value::Bool(false)
        );
    }

    #[test]
    fn unknown_format_is_none() {
        assert!(schema_json("spreadsheet").is_none());
    }
}
