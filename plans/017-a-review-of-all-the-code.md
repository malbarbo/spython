# Plan: a review of all the code

Status: draft

The compiler grew to about 67 thousand lines of Rust and 15 thousand of
Python in small steps, each with a review of its own diff. No review has read
the whole: where each thing lives, which decisions are taken twice, what the
types allow and whether the names agree. This plan reads all of the code once,
with a workflow of agents that only read, and turns what holds into a list
that the plans of the fixes take as input. It is the shape of the review of
the wasm backend of gleam: 228 findings that held, in one file, closed by one
plan for each front.

This plan ends with the list. It changes no code.

## Scope

- In: `compiler/src`, `compiler/prelude`, `compiler/library/src`,
  `compiler/builtins/src`, `compiler/runner`, and what `engine` and `cli`
  compile without the feature `interpreter`, with the build scripts and
  the `Makefile`. About 97 thousand lines, with the unit tests in the files.
- The tests, only as a body of code: their organization, helpers and
  copies, not each case.
- Out: the code behind the feature `interpreter`, `wasm/`, `lib/`, the tables
  of Unicode, and the vendored files of `compiler/library/Lib`.

## The workflow

| Phase | Agents | What each one does |
|---|---|---|
| Read | 23 | reads one group of files whole, 3 to 6 thousand lines, and reports what they show |
| Cross | 7 | follows one theme over all the code: repeated decisions, where the code lives, types, state and functions, names, refusals and failures, tests with comments and docs |
| Merge | 1 | groups the findings that one change closes |
| Check | up to 10 | tries to refute up to 30 findings, or more when there are over 300, of files that are neighbours |
| Gaps | up to 6 | one agent says where the review is thin, up to 4 read again, one checks |

At most 47 agents, 16 at a time.

### What makes good use of the tokens

- Each line is read whole by one agent, and again only where a finding needs
  it. The themes list the cases with grep before they read.
- A finding says what it costs to who changes the code. One without a cost,
  or of taste, is not reported, and there is no number to reach.
- A bug comes with a program and the two outputs, of spython and of CPython.
  A program runs in under a second with the debug binary, so no agent builds.
- `PENDING.md` and the choices that a plan records are not findings.
- The merge runs before the check, so that a problem found by three agents is
  checked once.
- The checks go in batches of neighbours, so that one agent reads a file once
  for all its findings.
- A pilot goes first, with the two groups `class, first half` and `repr of the
  numbers and str` and the theme of the repeated decisions: 5 agents. I read
  what they give and correct the prompts. The full run resumes the pilot, and
  the calls whose prompts did not change come from the cache.

### What keeps it safe

- The agents do not edit, build or commit. They write their programs in a
  directory of the scratchpad. No code changes and no build runs while the
  workflow does, since the binary is the one of the commit under review.
- A finding without a verdict is listed as not checked, never dropped. The
  same holds for a file that an agent did not finish: the run says which, and
  I run it again.

## After the workflow

1. I run every bug again, read a sample of the findings of each front
   against the code, and read all of the ones of high severity.
2. The findings that hold go to `plans/review-findings.md`, by front, each with
   an id, its severity, its place, what is wrong and a proposal. The bugs go
   to `PENDING.md` as well. The commit says how many were found, merged and
   refuted.
3. I present the summary to the user, who decides the fronts and their order.
   The proposal is the order of gleam: the bugs, each with its test; the
   interfaces; one subject in each file; types and state; repeated decisions
   and long functions; names. The names come last because the fronts before
   them remove many of them.
4. Each front is a plan of its own, reviewed and approved before it starts, and
   its findings are checked again, since the front before it moved the code.
   A plan that only moves or renames compares the bytes of the modules that
   the corpus compiles to before and after.

Waves C and 2 (plans 016 and 014) wait for the run of the workflow. Whether
they also wait for the fronts is a decision of step 3.

## Options

- **Fixes inside the workflow**, refused: most of them touch the same files of
  `lower/`, so agents in parallel would conflict, and each commit needs the
  whole of the tests, which take minutes and much memory.
- **One agent for each finding in the check**, refused: it reads the same
  files again for each one.
- **Three votes for each finding**, refused: the plan of each front checks its
  findings again anyway, and a bug is settled by running it.
- **Agents that only look for differences from CPython**, left out: it is
  another kind of work, done by the hunts of plan 013 and by the official
  tests of the library.
- **The review after wave C**, refused: no step is half done now, and `bisect`,
  `graphlib` and `heapq` would come in over the code that the review changes.

## The script

`args` is `{ pilot: true, scratch: "<the scratchpad>" }` in the pilot, and
`pilot: false` with the `resumeFromRunId` of the pilot in the full run.

```js
export const meta = {
  name: 'review-of-the-code',
  description: 'Read all the code of the compiler and the checker, and check each finding',
  phases: [
    { title: 'Read', detail: 'one agent per group of files' },
    { title: 'Cross', detail: 'one agent per theme, over the whole code' },
    { title: 'Merge', detail: 'join the findings that describe the same problem' },
    { title: 'Check', detail: 'try to refute each finding' },
    { title: 'Gaps', detail: 'read again where the review is thin' },
  ],
}

const LOWER = 'compiler/src/lower/'
const EMIT = 'compiler/src/emit/'
const CPYTHON = 'compiler/src/cpython/'
const PRELUDE = 'compiler/prelude/__spython_prelude__/'
const ENGINE = 'engine/src/'
const at = (dir, names) => names.split(' ').map((name) => dir + name)

// The units of the pilot come first: the full run resumes the pilot, and only
// a prefix of the calls comes from the cache.
const PILOT_UNITS = 2
const UNITS = [
  ['class, first half', at(LOWER, 'class.rs:1-4311')],
  ['repr of the numbers and str', at(EMIT, 'repr/str.rs repr/int.rs repr/float.rs')],
  ['class, second half', at(LOWER, 'class.rs:4312-8622')],
  ['lower', at(LOWER, 'mod.rs')],
  ['expressions', at(LOWER, 'expr.rs shapes.rs library.rs')],
  ['prelude calls', at(LOWER, 'prelude.rs late.rs builtin_value.rs math.rs')],
  ['protocols', at(LOWER, 'special.rs protocol.rs structural.rs')],
  ['calls and closures', [...at(LOWER, 'call.rs closure.rs capture.rs'), 'compiler/src/spread.rs']],
  ['containers', at(LOWER, 'tuple.rs set.rs unpack.rs hash.rs index.rs identity.rs')],
  ['statements', at(LOWER, 'stmt.rs with.rs exceptions.rs name_error.rs vars.rs')],
  ['iteration and flow', [
    ...at(LOWER, 'iterators.rs consumer.rs comprehension.rs generator.rs yields.rs flow.rs class_flow.rs'),
    'compiler/src/live.rs',
  ]],
  ['modules and names', at(LOWER, 'modules.rs module_names.rs imported.rs resolve.rs private.rs binding.rs init.rs')],
  ['class values and formats', at(LOWER, 'class_value.rs enums.rs doctest.rs typing.rs format.rs percent.rs')],
  ['repr of the objects', at(EMIT, 'repr/mod.rs repr/array.rs repr/uniform.rs')],
  ['emit', at(EMIT, 'mod.rs generator.rs dispatch.rs')],
  ['module and runtime', at(EMIT, 'module.rs module/builtins.rs layout.rs runtime/mod.rs runtime/exc.rs runtime/host.rs')],
  ['ir and cpython', [
    ...at('compiler/', 'src/ir.rs src/lib.rs src/trap.rs build.rs'),
    ...at(CPYTHON, 'mod.rs names.rs constants.rs exception.rs re.rs enums.rs suggest.rs dataclasses.rs codecs.rs'),
    ...at(CPYTHON, 'traceback/mod.rs traceback/wide.rs traceback/tests.rs'),
  ]],
  ['prelude, re', at(PRELUDE, 're.py re_engine.py re_parser.py re_compiler.py re_constants.py re_casefix.py')],
  ['prelude, containers', at(PRELUDE,
    'dict.py set.py list.py tuple.py sort.py iterators.py range.py slices.py sequence.py arrays.py consumers.py')],
  ['prelude, the rest', [
    ...at(PRELUDE, 'str.py percent.py format.py int.py float.py math.py exceptions.py enum.py doctest.py calls.py'),
    ...at(PRELUDE, 'type.py values.py sys.py builtins.py operators.py number.py translate.py intrinsics.pyi'),
    'compiler/prelude/src/lib.rs',
  ]],
  ['checker and lints', at(ENGINE, 'checker.rs lints.rs')],
  ['engine, cli and library', [
    ...at(ENGINE, 'check.rs check/native.rs check/native/overlay.rs doctests.rs error.rs panic.rs format.rs'),
    ...at(ENGINE, 'format/native.rs spython_lib.rs lib.rs re.pyi'),
    ...at('cli/', 'src/main.rs src/wasmgc.rs src/config.rs build.rs'),
    ...at('compiler/', 'library/src/typed.rs library/src/stub.rs library/src/lib.rs runner/wasi.ts'),
    ...at('', 'engine/build.rs scripts/check_library.py scripts/coverage.sh Makefile'),
  ]],
  ['builtins', at('compiler/builtins/',
    'src/pow.rs src/round.rs src/gamma.rs src/log.rs src/lib.rs src/unicode.rs src/div.rs src/math.rs src/hash.rs src/tanh.rs build.rs')],
]

const PILOT_THEMES = 1
const THEMES = [
  ['repeated decisions', `The same decision taken in more than one place. Look for a match on the same
enum, or a test on the same types, that several files repeat, and for a rule that two layers hold: the
checker in engine/, the lowering, the emit, the prelude in Python and the list of names in
compiler/src/cpython/. Say which place should own the decision, and what breaks today when only one of
them changes.`],
  ['where the code lives', `The map of the modules: what each file of compiler/src is about, which
functions and types are in a file of another subject, which modules depend on each other in a cycle, what
is pub(crate) and could be private, and what lower/ knows of emit/ and the opposite. Give one finding per
move, with the names that move and the file they go to, and one finding with the layout you propose for
compiler/src/lower, in which no file has more than about 1500 lines and each has one subject.`],
  ['types', `Every struct, enum and alias of compiler/src, compiler/library and engine/src. Look for flags
and Option fields of which only some combinations make sense, a String or a &str with a fixed set of
values, a bare number that is an id, a tuple that wants names, two types for one concept, and a variant
that no code builds.`],
  ['state and functions', `The state that the lowering and the emit keep: the fields of the contexts that
are passed as &mut, who writes each one, which are set and restored by hand, and which could be an argument
or a return value. Then the longest functions and the ones with the most params: which jobs each one does,
and where it splits.`],
  ['names', `The vocabulary of the code. Build a list of the concepts and of the words the code uses for
each one. Report one concept with two names, one name for two concepts, a function whose name says less or
something else than what it does, a prefix or a suffix that is not used in the same way everywhere, and an
abbreviation that only one file uses. Propose one word per concept. Join in one finding the names that one
rename closes.`],
  ['refusals and failures', `How the code fails. Find each fallback that hides a failure, each unwrap_or,
ok(), let _ and wildcard arm that swallows a case, each panic or trap that a program accepted by the
checker can reach, each message that does not say what is missing, and the messages that say the same thing
in different words. A program that is accepted must give the result of CPython, and one that is not
supported must be refused with a message.`],
  ['tests, comments and docs', `First the tests as a body of code: compiler/tests, cli/tests and the
#[cfg(test)] modules. Their helpers, the files with more than one subject, the helpers that are copied, and
the parts of the compiler that no test names. Do not review each case. Then the comments that tell history
or that the code no longer obeys, and the lines of AGENTS.md, PENDING.md and docs/ that the code
contradicts.`],
]

const FRONTS = ['bug', 'interface', 'organization', 'types and state', 'repeated decisions', 'names', 'tests', 'comments and docs']
const SEVERITIES = ['high', 'medium', 'low']
const object = (properties) => ({ type: 'object', properties, required: Object.keys(properties) })
const list = (items) => ({ type: 'array', items })
const text = { type: 'string' }

const FINDINGS = object({
  read: list(text),
  findings: list(object({
    front: { enum: FRONTS },
    severity: { enum: SEVERITIES },
    title: text,
    places: list(text),
    evidence: text,
    cost: text,
    proposal: text,
  })),
})
const GROUPS = object({ groups: list(list({ type: 'integer' })) })
const VERDICTS = object({
  verdicts: list(object({
    id: { type: 'integer' },
    verdict: { enum: ['holds', 'partly', 'refuted'] },
    severity: { enum: SEVERITIES },
    evidence: text,
    proposal: text,
  })),
})
const GAPS = object({ gaps: list(object({ title: text, question: text, files: list(text) })) })

const RULES = `You are part of a review of spython, a compiler from Python to WasmGC, in the current
directory. Work only by reading: do not edit, build, commit, or run cargo, make or git commands that write.
Other agents read the same tree at the same time. Do not start agents.

To run a program, write it in ${args.scratch}/<a name of your own>/ and run, from the root of the repository:
  nix develop -i --keep HOME --keep USER -c bash -c 'target/debug/spython run --backend wasmgc FILE; $PYTHON FILE'
The first is the compiler and the second is CPython 3.13.5, which is the reference. The binary is built from
the current commit.

The repository records what is known. Before you report something, grep PENDING.md and plans/ for it: an
item of PENDING.md is not a finding, and neither is a choice that a plan records with its reason, unless you
show that the reason no longer holds. The vendored files in compiler/library/Lib and the code behind the
feature "interpreter" are out of the review.`

const REPORT = `A finding names a problem of the code as it is, with the cost it has: what a person who
changes this code gets wrong, or has to do twice. A finding without such a cost is not reported, and neither
is a matter of taste, the size of a file by itself, or what clippy or rustfmt would say. There is no target
number: an empty list is a good answer.
- title: one line that says the problem, not the topic.
- places: "path:line" of each place, from the file and not from memory, the main one first.
- evidence: the names and the code that show it. For a bug, the whole program, what CPython prints and what
  spython prints, both from a run. A bug you could not reproduce is not reported as a bug.
- proposal: the concrete change, with the names of the functions or types it leaves.
- severity: high for a wrong result, or a design that makes the next changes wrong; medium for what costs
  time in most changes near it; low for the rest.
- front: "bug" is a wrong result, a crash or a refusal without a message; "interface" is what a crate or a
  module shows to the others; "organization" is where the code lives; "types and state" is a type that
  allows a value that makes no sense, or state that is hard to follow; "repeated decisions" also has the long
  functions; the others are what they say.`

const readPrompt = ([name, files]) => `${RULES}

Review these files, the group "${name}":
${files.map((file) => `- ${file}`).join('\n')}

Read every line of them, in parts if they are long, before you write any finding. "path:a-b" is a range of
lines: read it whole, and the rest of the file only as you need it. Follow a call to another file when a
finding depends on it. Look at the code as the person who will keep it for years: is each thing in the right
place, does each type allow only what makes sense, is a decision taken once, does each name say what the
thing is, does each comment say why, is there a simpler form, and is there an input for which it is wrong.
The review of the whole code by theme is the work of others: report what these files show.

In read, give each path of the list that you read to the end, written as in the list.

${REPORT}`

const themePrompt = ([name, theme]) => `${RULES}

Review one theme over the whole code, "${name}":
${theme}

The code is in compiler/src, compiler/prelude, compiler/library, compiler/builtins/src, engine/src and cli/src.
Other agents read each file from start to end; your work is what is only seen across files. Use grep and
small scripts to list all the cases before you judge any of them, then read each case that you report. In
read, give the paths that you read.

${REPORT}`

const mergePrompt = (findings) => `Below are the findings of a review of the code in the current directory, by
agents that did not see each other's work. Group the ones that a single change would close because they
describe the same problem. Findings that only share a file or a topic stay apart. Return in groups only the
groups of two or more ids, the best described first, and no id in two groups. Open the code when the text
does not settle it. Do not edit anything.

${JSON.stringify(findings.map(({ id, front, title, places, proposal }) => ({ id, front, title, places, proposal })))}`

const checkPrompt = (findings) => `${RULES}

Below are findings of a review of this code, by other agents. Try to refute each one: open every place it
names, read around it, look for the reason the code is as it is, in the comments, in plans/ and in git log or
git blame, and check that the proposal compiles in principle, covers all the places and does not lose a case.
For a bug, run the program again on both sides.
Return one verdict for each id:
- holds: the problem is there and the proposal is a good one.
- partly: the problem is there, but smaller, in other places, or with another solution.
- refuted: it is not there, it has no real cost, it is a recorded choice, or the change is worse than it.
evidence says what you saw that decides it. proposal is the change you would make, corrected where needed; it is
empty when refuted. severity is yours, by the same scale: high is a wrong result or a design that makes the next
changes wrong, medium costs time in most changes near it, low is the rest.

${JSON.stringify(findings)}`

const gapsPrompt = (kept, coverage) => `${RULES}

A review of this code has just ended. Below are the groups of files with the number of findings of each one,
and the titles of the findings that held. Say what it missed: a file or a subject with fewer findings than its
size and its history of fixes suggest, a problem that was found in one place and has siblings nobody looked
for, two findings that contradict each other. Look at the code to confirm that a gap is likely. Return at most
4 gaps, the ones most worth another reading, each with a precise question and the files that answer it. An
empty list is a good answer.

${JSON.stringify({ coverage, kept })}`

const gapPrompt = (gap) => `${RULES}

A review of this code left this gap: ${gap.title}
${gap.question}
Read these files, and what they lead to: ${gap.files.join(', ')}. In read, give the paths that you read.

${REPORT}`

const BATCH = 30
const MOST_CHECKERS = 10

const check = async (findings, most, phase) => {
  if (findings.length === 0) return []
  // Neighbours in the code go to the same agent, which then reads it once.
  const sorted = findings.toSorted((a, b) => (a.places[0] ?? '').localeCompare(b.places[0] ?? '', 'en', { numeric: true }))
  const size = Math.ceil(sorted.length / Math.min(most, Math.ceil(sorted.length / BATCH)))
  const batches = Array.from({ length: Math.ceil(sorted.length / size) }, (_, i) => sorted.slice(i * size, (i + 1) * size))
  const answers = await parallel(batches.map((batch, i) => () =>
    agent(checkPrompt(batch), { label: `check ${i + 1}`, phase, schema: VERDICTS })))
  const verdicts = new Map(answers.filter(Boolean).flatMap((answer) => answer.verdicts).map((v) => [v.id, v]))
  return sorted.map((finding) => ({ ...finding, check: verdicts.get(finding.id) ?? null }))
}

const pilot = args.pilot
const units = pilot ? UNITS.slice(0, PILOT_UNITS) : UNITS
const themes = pilot ? THEMES.slice(0, PILOT_THEMES) : THEMES

// The calls of the pilot are the first ones of both runs, in the same order.
const readers = [
  ...units.slice(0, PILOT_UNITS).map((unit) => ({ unit })),
  ...themes.slice(0, PILOT_THEMES).map((theme) => ({ theme })),
  ...units.slice(PILOT_UNITS).map((unit) => ({ unit })),
  ...themes.slice(PILOT_THEMES).map((theme) => ({ theme })),
]
const reports = await parallel(readers.map(({ unit, theme }) => () =>
  unit
    ? agent(readPrompt(unit), { label: unit[0], phase: 'Read', schema: FINDINGS })
    : agent(themePrompt(theme), { label: theme[0], phase: 'Cross', schema: FINDINGS })))

let next = 1
const numbered = (report, source) => report.findings.map((finding) => ({ id: next++, source, ...finding }))
const found = []
const coverage = []
const unread = []
readers.forEach(({ unit, theme }, i) => {
  const name = (unit ?? theme)[0]
  const report = reports[i]
  if (!report) {
    unread.push(name)
    return
  }
  const findings = numbered(report, name)
  found.push(...findings)
  if (unit) {
    unread.push(...unit[1].filter((file) => !report.read.includes(file)))
    coverage.push({ group: name, files: unit[1], findings: findings.length })
  }
})
log(`${found.length} findings; not read: ${unread.join(', ') || 'none'}`)

const merged = found.length > 1 ? await agent(mergePrompt(found), { label: 'merge', phase: 'Merge', schema: GROUPS }) : null
const byId = new Map(found.map((finding) => [finding.id, finding]))
const taken = new Set()
for (const group of merged?.groups ?? []) {
  const ids = group.filter((id) => byId.has(id) && !taken.has(id))
  if (ids.length < 2) continue
  ids.forEach((id) => taken.add(id))
  const [first, ...rest] = ids
  byId.get(first).same = rest.map((id) => byId.get(id))
  rest.forEach((id) => byId.delete(id))
}
log(`${byId.size} findings after the merge${merged ? '' : ', which did not run'}`)

const checked = await check([...byId.values()], MOST_CHECKERS, 'Check')

if (!pilot) {
  const kept = checked.filter((finding) => finding.check?.verdict !== 'refuted').map(({ front, title, places }) => ({ front, title, place: places[0] }))
  const gaps = (await agent(gapsPrompt(kept, coverage), { label: 'gaps', phase: 'Gaps', schema: GAPS }))?.gaps ?? []
  if (gaps.length > 4) log(`gaps left out: ${gaps.slice(4).map((gap) => gap.title).join('; ')}`)
  const more = await parallel(gaps.slice(0, 4).map((gap) => () =>
    agent(gapPrompt(gap), { label: gap.title, phase: 'Gaps', schema: FINDINGS })))
  const extra = more.flatMap((report, i) => report ? numbered(report, `gap: ${gaps[i].title}`) : [])
  checked.push(...await check(extra, 1, 'Gaps'))
}

const unchecked = checked.filter((finding) => !finding.check).length
log(`${checked.length} findings, ${unchecked} without a verdict`)
return { unread, coverage, merged: merged !== null, findings: checked }
```
