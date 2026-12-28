# The conformance corpus

One set of programs that every engine of `fj` must treat alike.
`tests/conformance.rs` runs it.

```bash
cargo test --test conformance                          # fj check, interpreter, VM
cargo test --features native,llvm --test conformance   # all eight engines (needs LLVM 18)
```

## A program

`programs/<group>/<name>.fj`. The comments at its top say what it must do:

| Line | Meaning |
|---|---|
| `// EXPECT: <text>` | A line of standard output. Any number of these, in order. |
| `// EXPECT-ERROR: <code>` | The program must stop with this error. |
| `// EXPECT-FAIL` | The program must stop with an error, where no code can be named. |

A program without any of these prints nothing and ends with status 0.

With an `RE` code (an error of a running program) the `EXPECT` lines are
what the program prints before the error. Every other code is found by the
front end: the program prints nothing, and `fj check` must report the code
too.

## The engines

| Name | What runs | In a build with |
|---|---|---|
| `check` | `fj check` | |
| `interpreter` | `fj run` (the reference) | |
| `vm` | `fj run --vm` | |
| `jit` | `fj run --jit` | `native` |
| `native` | `fj run --native` | `native` |
| `build` | `fj build`, then the executable | `native` |
| `llvm` | `fj run --llvm` | `llvm` |
| `build-llvm` | `fj build --backend llvm`, then the executable | `llvm` |

`tiers.txt` gives each engine its tier: `tier-1` for `fj check` and the
interpreter, `experimental` for the others. The test
`an_engine_says_that_it_is_experimental_exactly_when_it_is` holds the
command line to it: an experimental engine prints a note on standard
error when it runs or builds a program, a tier 1 engine prints none.
LLVM is tier 1 for kernel builds (`--no-std`), which print no note and
which this corpus of hosted programs does not measure.

`python3 scripts/support_matrix.py --write` turns the programs, the
baselines and the tiers into `docs/SUPPORT_MATRIX.md`; the gate fails
when that file is not what they say.

An engine has a test only in a build that contains it, so a build without
a feature does not report that engine as passed. `fj check` is not judged
on a program with `EXPECT-FAIL`: the head does not say whether the front
end must find the error.

## The baselines

`baseline/<engine>.txt` lists what an engine does differently, one line
for each program:

```text
<program> <kind> <finding>
08match/guard wrong-output cranelift-5
```

| Kind | The engine |
|---|---|
| `wrong-output` | ended with status 0 and printed something else; or stopped with the right error after printing something else |
| `wrong-error` | stopped, as it must, with another error |
| `accepted` | ran a program that must fail |
| `error` | stopped with an error on a program that must run |
| `refused` | said that it does not support the program (status 4) |
| `exit-status` | printed the right output and ended, without a message, with a status that is not 0 |
| `crash` | was ended by a signal, a Rust panic or an overflow of the stack |
| `timeout` | had to be ended after 30 seconds |
| `unstable` | passes or prints something else from one run to the next |
| `undefined` | does something else from one run to the next, and never what the program expects: a write outside an array on an engine that does not check crashes in one run and shows nothing in the next |

`<finding>` is the id of a finding in `docs/audit_v37/` that explains the
difference.

A test fails when

- an engine differs on a program that has no line (`NEW`): fix the engine,
  or add the line with its finding;
- a program with a line passes (`NO LONGER NEEDED`): remove the line. This
  is how a repair shows up, and why a baseline can only shrink by itself;
- an engine differs in another way than its line says (`CHANGED`);
- a line names a program that is not there, or a finding that the audit
  does not have.

An `unstable` line is the exception to the second rule: it is not noticed
when the program becomes stable. No line is `unstable` today. An
`undefined` line accepts every result but a pass; `16array/oob_write` has
one for each engine that generates code.

## Changing the corpus

Add the program, run the tests, and deal with each engine that differs.

`FJ_CONFORMANCE_BLESS=1 cargo test --features native,llvm --test conformance`
writes the baselines from what the engines do now, after running each
program five times. A line keeps the finding it had. A new line gets
`UNASSIGNED`, which the tests do not accept: name the finding.

## What the baselines are for

A debug build of `fj` on Linux x86-64, which is what `cargo test` builds
and what CI runs with both features. The three engines without a feature
also run on macOS and Windows in CI.

The findings of the first baselines (2026-12-28) were assigned by rule,
from the engine, the kind and the group of the program, not by tracing
each difference to its cause. Where the reference interpreter itself
differs, every engine that differs in the same way cites the same finding.
Correct a line when you know better.

## Where the programs come from

Groups `01int` to `31spec` are the 240 programs of the backend matrix of
HONEST_AUDIT_V37. `00audit` holds programs from the report's "Reproduce
the core of it in five minutes", with the output that is right, and
programs for repairs made since.
