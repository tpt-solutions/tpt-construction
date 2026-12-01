# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `prequal`: `PrequalRecord`, `Criterion`, `PrequalDecision` and `evaluate`
  (qualified, conditional or rejected, with reasons).
- `insurance`: `Policy`, `CoverageKind`, `CoverageRequirement`, `ComplianceGap` and
  `check_compliance`.
- `payapp`: `SubcontractPayApp` and `compute` (retention, net earned, amount due),
  `SubtierClaim` and `pay_when_paid`.
- `SubError`.
