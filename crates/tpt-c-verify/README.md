# tpt-c-verify

A constraint engine over the neutral model, for compliance checks. It is a predicate
engine, not a theorem prover. A rule set has versioned metadata and a list of rules.
Each rule decides, element by element, whether it applies and whether the element
passes.

Part of the [tpt-construction](../../README.md) workspace.

## What it does

- `RuleSet` with `RuleSetMeta` (id, version, title, source). Rule sets without an id
  or version are refused, and so are duplicate rule ids.
- `Rule::constraint` takes a declarative `Constraint`: `MinQuantity`,
  `MaxQuantity`, `RequiredProperty`, or `RequiredMaterial`. A rule can be limited to
  one element category.
- `Rule::custom` takes closures for anything the declarative forms cannot express.
- `verify` returns a `ComplianceReport`: the rule-set id and version, the source
  reference, every applicable result with its reason, and the pass and fail counts.
- `compliance_event` turns a report into a `tpt_c_events::DomainEvent::ComplianceChecked`,
  so the audit trail records which rule-set version produced the outcome.

## Rule sets as data

`declarative::DeclarativeRuleSet` reads a rule set from JSON: metadata plus rules,
each with one `Constraint`. Unknown fields are refused. The command line
(`tpt verify`) and the wasm binding (`verify_json`) use this format, so a rule set
can be checked and versioned like any other input. Closures remain available in
Rust for checks the constraints cannot express.

## What it does not contain

**No regulatory rule content.** The NZBC clause E2 (external moisture) and F6
(safety from falling) rule sets are not written here. Each needs its clause text
checked by someone qualified to read it, and each should be stored as a rule set with
its source and edition set. This crate supplies the engine that would run them.

## JSON Schema

With the `schema` feature, `DeclarativeRuleSet` implements `JsonSchema`, and `tpt schema rules`
prints the schema for a rule-set file. The schema describes the file format only. Rule sets are
self-tested when they are installed (`tpt rules install`), which the schema does not do.

## Limits

- Constraints look at one element at a time. Relationships between elements are not
  modelled.
- A `Fail` reason is free text, and it is not localised.

## Example

```rust
use tpt_c_verify::{verify, Constraint, Rule, RuleSet, RuleSetMeta};

let mut set = RuleSet::new(RuleSetMeta {
    id: "example".into(),
    version: "0.1.0".into(),
    title: "Example checks".into(),
    source: "not yet confirmed".into(),
})?;
set.add(Rule::constraint(
    "R1",
    "Walls record a material",
    Some("Wall"),
    Constraint::RequiredMaterial,
)?)?;
let report = verify(&project, &set);
println!("compliant: {}", report.is_compliant());
```

## Minimum supported Rust version

Stable Rust 1.86+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
