# Plan: a review of all the code

Status: done, on 2026-12-26, in ecf321f4, from 1c533ad1. The user approved it on 2026-12-26, with
the limit of 65 agents. Three subagents checked it on 2026-12-26, against 4d95f03e.
One tested the script with fake agents that fail in 19 ways: it found that a
repeated id or an extra field lost findings in silence, made a call that fails
run again, and cut the batches from 30 to 20. One tried the prompts on
`modules.rs` and on the names: it cut `class.rs` by subject, where the draft
cut inside a function, wrote what is not a bug, and widened four themes. One
read plans 003 to 007 of gleam: it corrected the numbers, and wrote how a
finding is closed, how the bytes are compared and when the plan is done.

The compiler grew to about 67 thousand lines of Rust and 15 thousand of
Python in small steps, each with a review of its own diff. No review has read
the whole: where each thing lives, which decisions are taken twice, what the
types allow and whether the names agree. This plan reads all of the code once,
with a workflow of agents that only read, and turns what holds into a list
that the plans of the fixes take as input. It is the shape of the review of
the wasm backend of gleam: 262 findings, of which 228 still held six weeks
later, in one file, and one plan for each of five fronts. Those plans refused
about 27 of them, mostly copies that were short or a cost in speed or size that
the fix added, and the fronts before had already closed others.

This plan ends with the list. It changes no code. It is done when the list is
committed, the user has the summary, and `PENDING.md` has the fronts that the
user chose. It has no `/code-review` or `/simplify`, as there is no code.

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
| Check | up to 11 | tries to refute up to 20 findings, or more when there are over 220, of files that are neighbours |
| Gaps | up to 7 | one agent says where the review is thin, up to 4 read again, up to 2 check |

At most 49 agents, 16 at a time, and one more for each call that gives nothing
or leaves a finding without a verdict.

### What makes good use of the tokens

- Each line is read whole by one agent, and again only where a finding needs
  it. The themes list the cases with grep before they read.
- A finding says what it costs to who changes the code. One without a cost,
  or of taste, is not reported, and there is no number to reach.
- A bug comes with a program and the two outputs, of spython and of CPython.
  With the debug binary a small program takes 0.2 to 0.5 s, and one with `re`
  2 to 4 s, on a busy machine, so no agent builds.
- `PENDING.md` and the choices that a plan records are not findings.
- The merge runs before the check, so that a problem found by three agents is
  checked once.
- The checks go in batches of neighbours, so that one agent reads a file once
  for all its findings. A batch has 20, so that the last ones are checked with
  the care of the first.
- A pilot goes first, with the two groups `classes, their code` and `prelude,
  containers` and the theme of the repeated decisions: 3 readers, the
  merge and the checks of what they find. I read what they give and correct the
  prompts. The full run resumes the pilot and takes the 3 readers from the
  cache if their prompts did not change. `RULES` and `REPORT` are in all the
  prompts, so a change in them runs the 3 again. The merge and the checks of
  the pilot always run again, over all the findings.

### What keeps it safe

- The agents do not edit, build or commit. They write their programs in a
  directory of the scratchpad. No code changes and no build runs while the
  workflow does, since the binary is the one of the commit under review. I
  build it just before the start.
- A call that gives nothing runs once more, and the findings without a verdict
  go to a second round of checks. What is still without a verdict is listed as
  not checked, never dropped.
- The run returns the files that an agent did not finish, in `unread`, and the
  calls that failed, in `failed`. I give the files to one agent apart: to
  resume the run would repeat the calls after the one that failed.
- The result in the conversation is cut when it is long. I read it from the
  file of the run, with a script.

### What the pilot gave

6 agents, 910 thousand tokens and 7 minutes gave 26 findings: 19 held, 6 held in
part and one was refuted. I ran the five bugs again and all are real. The prompts
of the readers stay as they are. The merge missed two findings with one cause,
and every bug had a high severity, so the prompts of the merge and of the check
changed.

### What the full run gave

46 agents, with the 3 readers of the pilot from the cache, 8.2 million tokens and
25 minutes. No call failed and no file was left unread. The agents wrote 272
findings; 42 were joined to others, and of the 230 that were left 187 held, 42
held in part and one was refuted.

I ran the bugs again, 43 programs on both sides, and all are real. I read the 23
other findings of high and medium severity, and looked at the code of 8 of low.
Two bugs were hidden in the text of findings about design and have ids of their
own now, R273 and R274, and one, R038, was joined to a finding about design. So
`plans/review-findings.md` has 231 findings, 42 of them bugs. Four go against a
recorded decision and wait for the user.

## After the workflow

1. I run every bug again, read all the findings of high severity, the refuted
   ones too, and a sample of the others of each front against the code.
2. The findings that hold go to `plans/review-findings.md`, by front, each with
   an id, its severity, its place, what is wrong and a proposal. The file names
   the commit that its lines are of. A finding against a decision of a plan goes
   to a section of its own, with the plan and what changed since, and only the
   user reopens the decision. The bugs get a line in `PENDING.md`, with the id.
   The commit says how many were found, merged and refuted.
3. I present the summary to the user, who decides the fronts and their order.
   The proposal is the order of gleam: the bugs, each with its test; the
   interfaces; one subject in each file; types and state; repeated decisions
   and long functions; names. The names come last because the fronts before
   them remove many of them. Tests, comments and docs go with the front of
   their code, and what is left goes at the end.
4. Each front is a plan of its own, reviewed and approved before it starts. It
   checks its findings again, takes the lines of `PENDING.md` on its subject,
   and tries the doubtful proposals in a worktree: in gleam that found bugs that
   the review had missed. It says which findings it closes and which it refuses,
   with the reason, and deletes both from the file. The front that moves code
   updates the lines of the findings that stay.

A step that only moves or renames gives the same bytes before and after.
`measure_corpus` prints only the total size, but `make test-rs` leaves the
module of each program that it runs in `target/tmp`, 3849 in a run of
2026-12-26, and the hashes of those files are the comparison. A module holds the
path of its program, so both runs are in the same checkout, and two runs on one
commit come first, to show which files are stable.

Waves C and 2 (plans 016 and 014) wait for the run of the workflow. Whether
they also wait for the fronts is a decision of step 3. A wave and a front never
run at the same time, since both change `lower/`. The branch has over 150
commits that were not pushed, so CI has not run on them: whether to push before
the first front that moves code is a decision of the user too.

## The limit of agents

The limit of 49 agents leaves 11 for the checks, so over 220 findings the
batches grow, to about 44 at 480. The user agreed to raise `MOST_AGENTS` as
far as batches of 20 need, up to 65, if the pilot shows that many findings.
It did: about 9 for each reader, so near 260 in the full run. The
cost of a check follows its findings, so the tokens should be near the same.

## Options

- **Fixes inside the workflow**, refused: most of them touch the same files of
  `lower/`, so agents in parallel would conflict, and each commit needs the
  whole of the tests, which take minutes and much memory.
- **One agent for each finding in the check**, refused: it reads the same
  files again for each one.
- **Three votes for each finding**, refused: the plan of each front checks its
  findings again anyway, and a bug is settled by running it.
- **Agents that only look for differences from CPython**, left out: it is
  another kind of work, which the official tests of the library do.
- **The review after wave C**, refused: step 13 is done and step 14 has not
  started, and steps 14 to 16 would add to the code that the review changes. The
  commits of step 13 had no `/code-review` yet, which the end of wave C still
  does.

## The script

`args` is `{ pilot, scratch, deno, python }`: `pilot` is `true` in the pilot,
and `false` in the full run, which has the `resumeFromRunId` of the pilot;
`scratch` is a directory of the scratchpad; `deno` is the directory of the deno
of the flake, and `python` is its `$PYTHON`. With the two paths an agent runs a
program without the shell of the flake, which took up to 14 s to open with
several agents at work.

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

// Without this, args given as a string would start the full run.
if (typeof args?.pilot !== 'boolean' || !args.scratch || !args.deno || !args.python) {
  throw new Error('args is { pilot: boolean, scratch: path, deno: path, python: path }')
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
  ['classes, their code', at(LOWER, 'class.rs:3054-7027 class_flow.rs')],
  ['prelude, containers', at(PRELUDE,
    'dict.py set.py list.py tuple.py sort.py iterators.py range.py slices.py sequence.py arrays.py consumers.py')],
  ['classes, their declaration', at(LOWER, 'class.rs:1-3053 class.rs:7028-8622 init.rs')],
  ['lower', at(LOWER, 'mod.rs')],
  ['expressions', at(LOWER, 'expr.rs shapes.rs library.rs')],
  ['prelude calls', at(LOWER, 'prelude.rs late.rs builtin_value.rs math.rs')],
  ['protocols', at(LOWER, 'special.rs protocol.rs structural.rs')],
  ['calls and closures', at(LOWER, 'call.rs binding.rs closure.rs capture.rs')],
  ['containers', at(LOWER, 'tuple.rs set.rs unpack.rs hash.rs index.rs identity.rs')],
  ['statements', at(LOWER, 'stmt.rs with.rs exceptions.rs name_error.rs vars.rs')],
  ['iteration and flow', at(LOWER, 'iterators.rs consumer.rs comprehension.rs generator.rs yields.rs flow.rs')],
  ['modules and the library', [
    ...at(LOWER, 'modules.rs module_names.rs imported.rs resolve.rs private.rs'),
    ...at('compiler/library/', 'src/typed.rs src/stub.rs src/lib.rs stubs/colorsys.pyi'),
    'scripts/check_library.py',
  ]],
  ['class values and formats', at(LOWER, 'class_value.rs enums.rs doctest.rs typing.rs format.rs percent.rs')],
  ['repr of the numbers and str', at(EMIT, 'repr/str.rs repr/int.rs repr/float.rs')],
  ['repr of the objects', at(EMIT, 'repr/mod.rs repr/array.rs repr/uniform.rs')],
  ['emit and the passes', [...at(EMIT, 'mod.rs generator.rs dispatch.rs'), ...at('compiler/src/', 'spread.rs live.rs')]],
  ['module and runtime', at(EMIT, 'module.rs module/builtins.rs layout.rs runtime/mod.rs runtime/exc.rs runtime/host.rs')],
  ['ir and cpython', [
    ...at('compiler/', 'src/ir.rs src/lib.rs src/trap.rs build.rs'),
    ...at(CPYTHON, 'mod.rs names.rs constants.rs exception.rs re.rs enums.rs suggest.rs dataclasses.rs codecs.rs'),
    ...at(CPYTHON, 'traceback/mod.rs traceback/wide.rs traceback/tests.rs'),
  ]],
  ['prelude, re', at(PRELUDE, 're.py re_engine.py re_parser.py re_compiler.py re_constants.py re_casefix.py')],
  ['prelude, the rest', [
    ...at(PRELUDE, 'str.py percent.py format.py int.py float.py math.py exceptions.py enum.py doctest.py calls.py'),
    ...at(PRELUDE, 'type.py values.py sys.py builtins.py operators.py number.py translate.py intrinsics.pyi'),
    'compiler/prelude/src/lib.rs',
  ]],
  ['checker and lints', at(ENGINE, 'checker.rs lints.rs')],
  ['engine and cli', [
    ...at(ENGINE, 'check.rs check/native.rs check/native/overlay.rs doctests.rs error.rs panic.rs format.rs'),
    ...at(ENGINE, 'format/native.rs spython_lib.rs lib.rs re.pyi'),
    ...at('cli/', 'src/main.rs src/wasmgc.rs src/config.rs build.rs'),
    ...at('', 'compiler/runner/wasi.ts engine/build.rs scripts/coverage.sh Makefile'),
  ]],
  ['builtins', at('compiler/builtins/',
    'src/pow.rs src/round.rs src/gamma.rs src/log.rs src/lib.rs src/unicode.rs src/div.rs src/math.rs src/hash.rs src/tanh.rs build.rs')],
]

const PILOT_THEMES = 1
const THEMES = [
  ['repeated decisions', `The same decision taken in more than one place. Look for a match on the same
enum, or a test on the same types, that several files repeat, and for a rule that two layers hold: the
checker in engine/, the lowering, the emit, the prelude in Python and the list of names in
compiler/src/cpython/. The lists of names, of modules and of methods that have to agree are the first to
compare. Say which place should own the decision, and what breaks today when only one of them changes. The
same syntax with different meanings is not a repeated decision.`],
  ['where the code lives', `The map of the modules: what each file of compiler/src is about, which
functions and types are in a file of another subject, which modules depend on each other in a cycle, and what
lower/ and emit/ know of each other beyond ir.rs. Give one finding per destination, with the names that move
there, one finding with all that is more visible than its uses need, and one with the layout you propose for
compiler/src/lower, in which no file has more than about 1500 lines and each has one subject. Here the size
of a file counts.`],
  ['types', `Every struct, enum and alias of compiler/src, compiler/library and engine/src. Look for flags
and Option fields of which only some combinations make sense, a String or a &str with a fixed set of
values, a bare number that is an id, a tuple that wants names, two types for one concept, and a variant
that no code builds. Then the IR as the contract between lower/ and emit/: what compiler/src/ir.rs allows and
emit/ meets with an expect, an unreachable or an assert, and what a node asks of the lowering that only a
comment says.`],
  ['state and functions', `The state that the lowering and the emit keep: the Cell and RefCell fields of
Lowering in compiler/src/lower/mod.rs and the contexts that emit/ passes as &mut. Who writes each field, which
ones are set and restored by hand, which could be an argument or a return value, and which only hold in one
phase. Then the order of the phases of the lowering, with the functions that are written late or written
again: what breaks when a step moves, and whether the code or only a comment keeps the order. Then the longest
functions and the ones with the most params: which jobs each one does, and where it splits.`],
  ['names', `The vocabulary of the code. Start from the list of the types and of the methods of Lowering,
which are over a thousand in one namespace spread over the files of lower/, and group them by word. Report one
concept with two names, one name for two concepts, methods whose names do not tell them apart, a function whose
name says less or something else than what it does, and a prefix or a suffix that is not used in the same way
everywhere. A name that is private to one file or one function, as the struct of a visitor, may repeat in
another file. Propose one word per concept. Give one finding per concept, with all of its names, and not one
per name.`],
  ['refusals and failures', `How the code fails. Find each fallback that hides a failure, each unwrap_or,
ok(), let _ and wildcard arm that swallows a case, each panic or trap that a program accepted by the
checker can reach, each message that does not say what is missing, and the messages that say the same thing
in different words. An expect that states what the same function or its caller just made sure of is fine.
Look for the ones that trust the checker, the program or another phase, and try to reach them with a
program.`],
  ['tests, comments and docs', `First the tests as a body of code: compiler/tests, cli/tests and the
#[cfg(test)] modules. Their helpers, the files with more than one subject, the helpers that are copied, and
the parts of the compiler that no test names. Do not review each case. Then the comments that tell history
or that the code no longer obeys, and the lines of AGENTS.md and PENDING.md that the code contradicts. The
README, docs/ and the help of the CLI describe the published version on purpose: leave them out.`],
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

The sections Types, Functions, Errors and Comments of AGENTS.md are the standard of the code.
compiler/prelude/ is Python that the compiler itself compiles, and it takes a part of the language: propose
there only forms that the prelude already uses.

To run programs, write them in ${args.scratch}/<a name of your own>/ and run, from the root of the repository:
  for f in FILES; do PATH=${args.deno}:$PATH target/debug/spython run --backend wasmgc $f; echo "exit $?"; ${args.python} $f; echo "exit $?"; done
The first is the compiler and the second is CPython 3.13.5, which is the reference. The binary is built from
the current commit. A program needs the types of its parameters and results. These are not bugs: an error of
the checker, a refusal with "the wasmgc backend does not support", and a program that stops with a line
"spython: ..." that says why, as for an int out of 31 bits. A bug is a different output or exit, an "internal
error", or a trap of wasm. Run a program to settle a doubt that the code gave you, not to look for
differences.

The repository records what is known. Read PENDING.md whole before you start, and grep plans/ before you
report something. The plans up to 010 are in Portuguese, so grep for the names in the code and the text of
the messages too. An item of PENDING.md is not a finding, and neither is a choice that a plan records with
its reason, unless you show that the reason no longer holds: then the finding names the plan. That a case is
rare in the programs of students no longer is a reason, since spython is now a compiler of general use. Plan
017 is this review.

Search with git grep, which skips the files that git ignores, such as engine/src/trace.rs. Out of the review
are the vendored files in compiler/library/Lib, wasm/, lib/ and the code behind the feature "interpreter": in
engine/src the files completion, display, ffi, host, image, input, repl, run, shell and check/repl, in cli/src
interactive and repl_reader, and what a cfg of the feature marks in the other files.`

const REPORT = `A finding names a problem of the code as it is, with the cost it has: what a person who
changes this code gets wrong, or has to do twice. A finding without such a cost is not reported, and neither
is a matter of taste, the size of a file by itself, or what clippy or rustfmt would say. There is no target
number: an empty list is a good answer. One problem in many places is one finding with all the places.
- title: one line that says the problem, not the topic.
- places: "path:line" of each place, from the file and not from memory, the main one first.
- cost: one or two sentences, with a change that a person would make and what goes wrong in it.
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
Other agents follow each theme over the whole code, so do not search it for the siblings of a problem: report
what these files show, and name a sibling that you met on the way.

In read, give each path of the list that you read to the end, written as in the list.

${REPORT}`

const themePrompt = ([name, theme]) => `${RULES}

Review one theme over the whole code, "${name}":
${theme}

The code is in compiler/src, compiler/prelude, compiler/library/src, compiler/builtins/src, engine/src and
cli/src. Other agents read each file from start to end; your work is what is only seen across files. Use grep
and small scripts to list all the cases before you judge any of them, then read each case that you report,
with its callers. In read, give the paths of the files that you opened.

${REPORT}`

const mergePrompt = (findings) => `Below are the findings of a review of the code in the current directory, by
agents that did not see each other's work. Group the ones that a single change would close because they
describe the same problem, also when one calls it a bug and the other a repetition or a comment, or when the
change of one closes the other. Findings that only share a file or a topic stay apart. Return in groups only the
groups of two or more ids, the best described first, and no id in two groups. The findings are in the order of
their main places, but two of the same problem can be far apart. A long proposal is cut. Open the code only
when the text does not settle it. Do not edit anything.

${findings.map(({ id, front, title, places, proposal }) =>
  JSON.stringify({ id, front, title, places, proposal: proposal.slice(0, 400) })).join('\n')}`

const checkPrompt = (findings) => `${RULES}

Below are findings of a review of this code, by other agents. Try to refute each one: open every place it
names, read around it, look for the reason the code is as it is, in the comments, in plans/ and in git log or
git blame, and check that the proposal compiles in principle, covers all the places and does not lose a case.
For a bug, run the program again on both sides. A change that is large or touches many files is not refuted
for that alone. Weigh what the change costs in the size or the speed of the compiled programs, and whether the
copies it joins are short or differ on purpose.
Return one verdict for each id:
- holds: the problem is there and the proposal is a good one.
- partly: the problem is there, but smaller, in other places, or with another solution.
- refuted: it is not there, it has no real cost, it is a recorded choice, or the change is worse than it.
evidence says what you saw that decides it. proposal is the change you would make, corrected where needed; it is
empty when refuted. severity is yours, by a finer scale: high is a wrong result, a crash or an internal error that
an ordinary program can meet, or a design that already made a change wrong; medium is a wrong result that only
a rare program meets, or what costs time in most changes near it; low is a message that differs, or the rest.
same has the findings that another agent joined to a finding because one change closes them all. The verdict
of the finding counts for them too, so look at their places as well. Give one of them a verdict of its own, by
its id, only when it is a different problem or your verdict on it differs.

${JSON.stringify(findings)}`

const gapsPrompt = (review) => `${RULES}

A review of this code has just ended. Below are: in coverage and themesRead, the groups of files and
the themes, with the number of findings of each one; in unread, the groups, themes and files that no agent
finished; in known, the findings with their verdicts. Say what it missed: a file or a subject with fewer
findings than its size and its history of fixes suggest, a problem that was found in one place and has siblings
nobody looked for, two findings that contradict each other. Look at the code to confirm that a gap is likely. Return at most
4 gaps, the ones most worth another reading, each with a precise question and the files that answer it. An
empty list is a good answer.

${JSON.stringify(review)}`

const gapPrompt = (gap, known) => `${RULES}

A review of this code left this gap: ${gap.title}
${gap.question}
Read these files, and what they lead to: ${gap.files.join(', ')}. In read, give the paths that you read.

The review already has these findings in those files, with their verdicts. Do not report them again:
${JSON.stringify(known.filter(({ places }) => places.some((place) => gap.files.some((file) => place.startsWith(file.replace(/:.*/, ''))))))}

${REPORT}`

const MOST_AGENTS = 65
const GAP_READERS = 4
const GAP_CHECKERS = 2
// What the readers, the merge and the gaps leave of the agents.
const MOST_CHECKERS = MOST_AGENTS - UNITS.length - THEMES.length - 1 - (1 + GAP_READERS + GAP_CHECKERS)
const BATCH = 20

const failed = []
// A call that gives nothing runs again here, since to resume the run would repeat the calls after it too.
const ask = async (prompt, options, tries = 2) => {
  for (let i = 0; i < tries; i++) {
    let reason = 'no answer'
    try {
      const answer = await agent(prompt, options)
      if (answer) return answer
    } catch (error) {
      reason = String(error)
    }
    failed.push(`${options.label}: ${reason}`)
  }
  return null
}

// Neighbours in the code stay together, so that the agent that gets them reads it once.
const inOrder = (findings) =>
  findings.toSorted((a, b) => (a.places[0] ?? '').localeCompare(b.places[0] ?? '', 'en', { numeric: true }))

const check = async (findings, most, phase) => {
  const verdicts = new Map()
  // The second round takes the findings that the first one left without a verdict.
  for (const round of ['check', 'check again']) {
    const pending = inOrder(findings.filter(({ id }) => !verdicts.has(id)))
    if (pending.length === 0) break
    const size = Math.ceil(pending.length / Math.min(most, Math.ceil(pending.length / BATCH)))
    const batches = Array.from({ length: Math.ceil(pending.length / size) }, (_, i) => pending.slice(i * size, (i + 1) * size))
    const answers = await parallel(batches.map((batch, i) => () =>
      ask(checkPrompt(batch), { label: `${round} ${i + 1}`, phase, schema: VERDICTS }, 1)))
    batches.forEach((batch, i) => {
      const ids = new Set(batch.flatMap(({ id, same = [] }) => [id, ...same.map((other) => other.id)]))
      for (const verdict of answers[i]?.verdicts ?? []) if (ids.has(verdict.id)) verdicts.set(verdict.id, verdict)
    })
  }
  // A joined finding with a verdict of its own is another problem, and leaves the group.
  return inOrder(findings).flatMap(({ same = [], ...finding }) => [
    { ...finding, same: same.filter(({ id }) => !verdicts.has(id)), check: verdicts.get(finding.id) ?? null },
    ...same.filter(({ id }) => verdicts.has(id)).map((other) => ({ ...other, joinedTo: finding.id, check: verdicts.get(other.id) })),
  ])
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
    ? ask(readPrompt(unit), { label: unit[0], phase: 'Read', schema: FINDINGS })
    : ask(themePrompt(theme), { label: theme[0], phase: 'Cross', schema: FINDINGS })))

let next = 1
const numbered = (report, source) => report.findings.map((finding) => ({ ...finding, id: next++, source }))
const found = []
const coverage = []
const themesRead = []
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
  } else {
    themesRead.push({ theme: name, filesRead: report.read.length, findings: findings.length })
  }
})
log(`${found.length} findings; not read: ${unread.join(', ') || 'none'}`)

const merged = found.length > 1 ? await ask(mergePrompt(inOrder(found)), { label: 'merge', phase: 'Merge', schema: GROUPS }) : null
const byId = new Map(found.map((finding) => [finding.id, finding]))
const taken = new Set()
for (const group of merged?.groups ?? []) {
  const ids = [...new Set(group)].filter((id) => byId.has(id) && !taken.has(id))
  if (ids.length < 2) continue
  ids.forEach((id) => taken.add(id))
  const [first, ...rest] = ids
  byId.get(first).same = rest.map((id) => byId.get(id))
  rest.forEach((id) => byId.delete(id))
}
log(`${byId.size} findings after the merge${merged ? '' : ', which did not run'}`)

const checked = await check([...byId.values()], MOST_CHECKERS, 'Check')

let gaps = []
if (!pilot) {
  const known = checked.map(({ front, title, places, check }) => ({ front, title, places, verdict: check?.verdict ?? 'not checked' }))
  gaps = (await ask(gapsPrompt({ coverage, themesRead, unread, known }), { label: 'gaps', phase: 'Gaps', schema: GAPS }))?.gaps ?? []
  if (gaps.length > GAP_READERS) log(`gaps left out: ${gaps.slice(GAP_READERS).map((gap) => gap.title).join('; ')}`)
  const more = await parallel(gaps.slice(0, GAP_READERS).map((gap) => () =>
    ask(gapPrompt(gap, known), { label: `gap: ${gap.title}`, phase: 'Gaps', schema: FINDINGS })))
  const extra = more.flatMap((report, i) => report ? numbered(report, `gap: ${gaps[i].title}`) : [])
  checked.push(...await check(extra, GAP_CHECKERS, 'Gaps'))
}

const unchecked = checked.filter((finding) => !finding.check).length
log(`${checked.length} findings, ${unchecked} without a verdict; calls that failed: ${failed.join('; ') || 'none'}`)
return { unread, failed, unchecked, merged: merged !== null, coverage, themesRead, gaps, findings: checked }
```

## What landed

The review found 231 findings, 42 of them bugs, in `plans/review-findings.md`.
Plan 018 closed the bugs. The user chose on 2026-12-26 one plan for all the
others, in place of one for each front: `plans/done/019-the-findings-of-the-review.md`,
with the findings of high and medium severity first and the low ones by the code
that they touch. R022, R171 and R172 go against a recorded decision and wait for
the user.
