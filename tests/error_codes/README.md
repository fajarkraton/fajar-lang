# One program for each error code

`tests/error_codes/<CODE>.fj` is a program that makes `fj` print the error
code it is named after. Its first line says how to run it:

```fajar
// RUN: check
fn main() { let x: i64 = "text" }
```

`// RUN: check` for a code that the front end finds, `// RUN: run` for an
error of a running program; arguments may follow (`run --vm`,
`run --max-memory 16`).

`tests/error_code_fixtures.rs` runs every program with the real `fj` and
fails when `fj` accepts it, panics, or fails without printing the code.

`no_program.txt` lists the codes of `docs/ERROR_CODES.md` that have no
program, each with the reason: the catalogue says the code is not
emitted, the analyzer reports another code in its place, the code needs a
feature or a second file, or no program was found. "No program found" is
what it says: somebody tried, it is not a proof that the code cannot be
printed.

`python3 scripts/audit_error_codes.py --strict` fails when a code of the
catalogue has neither a program nor a line, when it has both, and when a
program or a line names a code that the catalogue does not have. So a new
code needs one of the two, and a code that gets a program loses its line.

State on 2026-12-28: 143 codes in the catalogue, 69 with a program, 74
without (`python3 scripts/audit_error_codes.py --verbose` lists them).
