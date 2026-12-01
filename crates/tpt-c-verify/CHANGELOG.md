# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `declarative` module: rule sets as JSON data (`DeclarativeRuleSet`, `DeclaredRule`), built into a runnable `RuleSet`. Unknown fields are refused. Usable from the command line and wasm.
- `RuleSetMeta` now refuses unknown fields.
- `DeclarativeRuleSet::samples` and `check_samples`: self-tests (a model and its expected failure count) that a rule set must pass before it is installed.
- `RuleSet`, `RuleSetMeta`, `Rule` (declarative `Constraint`s and custom closures),
  `Outcome`, `CheckResult` and `ComplianceReport`.
- `verify`, which runs a rule set over a project and records the rule-set id and
  version.
- `compliance_event`, which produces a `ComplianceChecked` domain event.
- `VerifyError`.

No regulatory rule content is included. The NZBC clause E2 and F6 rule sets are
blocked on clause review.
- Optional `schema` feature (`schemars`): `DeclarativeRuleSet` implements `JsonSchema`. `tpt schema rules` prints the schema.
