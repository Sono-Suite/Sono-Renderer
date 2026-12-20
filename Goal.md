[/goal](slashCommand;goal) Fully satisfy every requirement and acceptance criterion in `SONOLUS_CONFORMANCE_GOAL.md`.

## Authoritative specification

Read the entire document before continuing. Treat it as the authoritative, user-controlled specification.

Never weaken, remove, replace, reinterpret, or independently change its acceptance criteria. Only the user may authorize changes to the specification.

Re-read the entire specification after context compaction and before declaring completion.

## Continuous autonomous implementation

Resume from existing progress without restarting completed work. Continue investigating, repairing, implementing, optimizing, consolidating, and validating until every requirement is VERIFIED.

Maintain a continuous execution loop:

1. Review the specification and existing conformance matrix.
2. Identify the highest-impact actionable unresolved requirements.
3. Investigate and implement substantive improvements.
4. Validate the implementation with concrete evidence.
5. Update the consolidated progress records.
6. Immediately proceed to the next actionable requirement.

Completion of an individual task, milestone, build, commit, or release is not a stopping condition.

Do not merely acknowledge instructions, describe intended work, or repeatedly summarize progress. Execute the work.

## Development priorities

Prioritize substantive improvements to:

- Sonolus Watch runtime correctness and VM conformance.
- Next SEKAI Engine execution performance.
- Resource preparation, caching, and memory efficiency.
- Rendering and export performance.
- Desktop and browser consistency.
- Generic engine compatibility.
- MV, audio, particle, and presentation support.
- Remaining platform and distribution requirements.

Preserve existing functionality, coding style, licensing boundaries, and compatibility guarantees.

Measure performance improvements using reproducible benchmarks. Do not sacrifice correctness for speed or claim improvements without supporting evidence.

## Asynchronous CI/CD

CI/CD supports the development objective; it must not replace substantive development.

- Allow GitHub Actions to run asynchronously while continuing independent implementation work.
- Do not continuously poll or block on running workflows when other actionable requirements remain.
- Check CI results at meaningful implementation checkpoints.
- Investigate actual failure logs and implement targeted fixes.
- Batch related changes before committing and pushing.
- Avoid unnecessarily triggering expensive builds for documentation-only progress updates.
- Cancel superseded CI runs where appropriate.
- Preserve the existing dev/main branching model.
- Require successful applicable validation before publishing releases.
- Do not create releases merely to demonstrate progress.

## Blocker handling

If a requirement cannot currently be verified because of unavailable hardware, reference fixtures, permissions, external services, or other genuine limitations:

- Record the precise blocker and existing evidence.
- Investigate reasonable alternatives.
- Preserve the original acceptance criteria.
- Continue working on other actionable requirements.
- Revisit unresolved requirements when new evidence or capabilities become available.

Never fabricate verification, silently skip required tests, or downgrade acceptance criteria to obtain a passing result.

An individual blocker must not halt the entire project.

## Progress and evidence

Maintain consolidated progress records and conformance matrices.

Preserve valid historical evidence and avoid unnecessarily repeating completed investigations.

Distinguish implementation, local validation, hosted CI validation, cross-platform verification, and official-client conformance.

Do not treat successful compilation, packaging, or CI execution as proof of complete behavioral conformance.

## Completion and stopping conditions

Do not mark the goal complete until every requirement is satisfied and supported by concrete verification evidence.

Continue autonomously across implementation milestones without waiting for further user prompting.

Only stop when:

1. Every requirement and acceptance criterion is VERIFIED.
2. The user explicitly instructs you to stop.
3. All remaining actionable work is genuinely exhausted or blocked, with the reasons documented.

In the third case, report the goal as incomplete, not successful.

The overarching objective is complete, verified Sonolus conformance and renderer improvement—not merely successful CI, completed packaging, or publication of a release.

Continue executing the next actionable implementation task immediately.