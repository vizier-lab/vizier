# Security Requirements Checklist: Google Workspace Addon and Gmail Trigger

**Purpose**: Test the *requirements* in [spec.md](../spec.md) for completeness, clarity and
measurability in the security domains this feature touches.
**Created**: 2026-12-12
**Feature**: [spec.md](../spec.md)
**Depth**: formal review gate (a reviewer signs this before implementation starts)
**Audience**: PR reviewer and the security-minded owner

## Threat model and hostile input

- [ ] CHK001 Is the threat model stated — a mailbox is a channel an attacker controls, and an unattended run reads it? [Completeness, Spec §Context, §Safety]
- [ ] CHK002 Is "untrusted" defined for every place mail or file content reaches the agent (payload, tool result, quoted draft text)? [Clarity, Spec §FR-017, §FR-041]
- [ ] CHK003 Is the fence's behaviour specified when the content itself contains the fence marker? [Edge Case, Gap]
- [ ] CHK004 Is the fixed sentence that marks content as data specified once and reused, rather than per tool? [Consistency, Spec §FR-017]
- [ ] CHK005 Are the size and count caps quantified for every path (body, results, attachments, calls per pass)? [Measurability, Spec §FR-044]
- [ ] CHK006 Is the behaviour defined when a payload cannot fit the hook's body limit? [Edge Case, Spec §FR-044, data-model §8]

## Tokens, secrets and credentials

- [ ] CHK007 Is every credential named and classified (client secret, refresh token, access token, authorization code, PKCE verifier, service-account token)? [Completeness, Spec §FR-002, §FR-004]
- [ ] CHK008 Is it stated where each credential lives at rest, and that the access token never does? [Clarity, Spec §FR-004, data-model §4]
- [ ] CHK009 Is "never in logs, telemetry, notifications, responses" made checkable by naming the outputs scanned? [Measurability, Spec §FR-042, SC-006]
- [ ] CHK010 Is the single-use, time-bounded, person-bound state requirement quantified (lifetime, binding, reuse)? [Measurability, Spec §FR-002]
- [ ] CHK011 Is it specified what a refused callback reveals — and that it must not distinguish its causes? [Clarity, Spec §FR-007]
- [ ] CHK012 Is the desktop loopback redirect restricted to a loopback host and the same callback path? [Clarity, Spec §FR-003, contracts/oauth.md §2]
- [ ] CHK013 Is credential rotation (a new client secret) covered, including what the person is told? [Coverage, Spec §Edge Cases]

## Scope minimisation

- [ ] CHK014 Is the scope set for each service stated exactly, and tied to a switch? [Completeness, Spec §FR-006, research R9]
- [ ] CHK015 Is "never ask for a scope no switched-on service needs" testable from the authorization request alone? [Measurability, SC-003]
- [ ] CHK016 Is scope escalation defined (state, tools, what reconnecting asks for)? [Coverage, Spec §FR-006, US6]
- [ ] CHK017 Is the send scope's absence in this version stated as a requirement rather than an implementation detail? [Clarity, Spec §FR-013, Out of Scope]
- [ ] CHK018 Is the one extra scope (Pub/Sub pull) justified, gated by its own switch, and off by default? [Consistency, Spec §FR-009, §FR-025]

## Push authenticity

- [ ] CHK019 Is every claim that must be checked named, with its accepted value? [Completeness, contracts/pubsub-push.md §2]
- [ ] CHK020 Is the failure answer specified as identical to an unknown hook, for every failure kind? [Consistency, Spec §FR-027]
- [ ] CHK021 Is the "no keys cached" state defined, including that it fails closed? [Edge Case, Gap → research R4]
- [ ] CHK022 Is clock skew bounded explicitly (one hour, matching the provider) rather than left to a library default? [Clarity, Spec §FR-027]
- [ ] CHK023 Is it stated that a notification is not an event, and why (duplicate-run risk)? [Clarity, Spec §FR-028, plan D9]
- [ ] CHK024 Is the at-least-once delivery assumption stated, and its consequence (idempotency) a requirement? [Coverage, Spec §FR-030]

## Unattended runs and irreversibility

- [ ] CHK025 Is the set of actions an unattended run may take bounded, and is the irreversible one excluded by construction? [Clarity, Spec §FR-013, SC-008]
- [ ] CHK026 Is the interaction with #228 (unattended sends) recorded as a dependency, not assumed? [Traceability, Spec §Out of Scope]
- [ ] CHK027 Is deactivation on addon removal specified with its user-visible reason? [Coverage, Spec §FR-012, US5]

## Data lifecycle

- [ ] CHK028 Is retention defined for each stored artifact (pending authorization, source state, event payload, draft)? [Completeness, Gap]
- [ ] CHK029 Is the 24-hour delivery memory sufficient for the duplicate cases named, and is that argued? [Consistency, Spec §FR-030, research R7]
- [ ] CHK030 Is what is *not* stored named (message bodies in state, attachment bytes in payloads, access tokens)? [Clarity, data-model §10]

## Failure and observability

- [ ] CHK031 Are transient and fatal failures distinguished, with the different user-visible outcome? [Clarity, Spec §FR-005, §FR-043, US5]
- [ ] CHK032 Is notification deduplication specified (one per distinct reason, not per pass)? [Measurability, Spec §FR-034]
- [ ] CHK033 Is a quota refusal required to back off rather than retry storm? [Measurability, Spec §FR-043]
- [ ] CHK034 Is the log content bounded — what may appear (kind, slug, fixed code) and what may not? [Clarity, Spec §FR-035, §FR-042]

## Test coverage of the requirements

- [ ] CHK035 Is there a positive, a negative and an anomaly case for each story, or is the gap intentional? [Coverage, Spec §User Scenarios, §Edge Cases]
- [ ] CHK036 Is a dummyplug end-to-end run required (new message → one run, duplicate push → no second, expired cursor → recovers)? [Coverage, Spec §Success Criteria, tasks T044, T053]
- [ ] CHK037 Is "a disabled service offers no tool and asks for no scope" a test in its own right, per switch? [Measurability, SC-003, tasks T030, T065]
- [ ] CHK038 Is "a token never appears in a response or a log" a scan over a failing run, not an assertion about one call? [Measurability, SC-006]

## Notes

- Items marked `[Gap]` had no requirement when this checklist was written: CHK003 (fence collision is
  specified in `contracts/tools.md` §Shared but not in the spec), CHK021 (the empty key cache is a
  contract detail), CHK028 (retention is spread across data-model sections, not one statement). They
  are acceptable at this level because the contract fixes them, but a reviewer should confirm the
  spec need not repeat them.
- CHK017 and CHK025 are the two that matter most for this version: the send path does not exist, so
  the safety is structural rather than a setting a person can flip by mistake.
