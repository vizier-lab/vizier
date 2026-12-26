# Specification Quality Checklist: On-Device Speech

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-27
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- Whisper and Kokoro are named once, to define "local speech model": people already choose them by name.
- SC-003 and SC-004 were met on one Apple M5 (research R10). Slower computers, and SC-009, are not measured yet.
- Moving call speech to the worker was folded in on 2026-12-27, as story 1 and FR-027 to FR-031. The plan must update the "Audio never rides the bus" rule in `docs/architecture/live-voice.md`.
