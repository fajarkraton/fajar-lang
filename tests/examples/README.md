# The gate for the examples and for the code in the documentation

`tests/examples_gate.rs` checks and runs every example and every `fajar`
code block of the documentation with the interpreter (`cargo test --test
examples_gate`, Linux only).

## Examples

Every `examples/**/*.fj` must pass `fj check`, run to status 0 within 30
seconds, and print what `expected/<path>.out` holds. The examples run in a
copy of `examples/`, each in its own directory.

`exceptions.txt` lists the examples for which that is not so:

| Kind | The example | The line gives |
|---|---|---|
| `check-error` | does not pass `fj check` | a finding of `docs/audit_v37` |
| `run-error` | passes `fj check` and stops with an error | a finding |
| `check-only` | is checked and not run: it waits for a client, talks to the network, opens a device, reads or writes a file by an absolute path such as `/tmp/x`, or takes more than a few seconds in a debug build | the reason |
| `run-only` | is run, and what it prints is not compared: it differs from run to run or from machine to machine | the reason |

The test fails when an example that is not listed fails or prints
something else, when an example listed as failing no longer fails (remove
its line), when a listed example does not exist, and when a recorded
output has no example that is compared with it.

A recorded output is what the interpreter printed on the day it was
recorded. It says that the output has not changed since, not that it is
right.

`FJ_EXAMPLES_BLESS=1 cargo test --test examples_gate` records the outputs
again for the examples that are not listed. Read the difference before
you commit it.

The gate must give the same answer on every machine. An example that
prints the time, random numbers or anything else that differs from run
to run is `run-only`. An example that needs something outside its own
directory (the network, a device, `/tmp`, `/proc`) is `check-only`: with
a network it would do something else than without, and a test should not
write outside its scratch directory. The first list (2026-12-28) was
made from several runs on one machine and from the builtins and paths
each example names, so an example of that kind may still be missing from
it: add the line when CI shows one.

## Code blocks

Every fenced block marked `fajar` or `fj` in `README.md`,
`docs/TUTORIAL.md`, `docs/EXAMPLES.md` and `book/src/**/*.md` must pass
`fj check` and run to status 0 within 10 seconds. Its output is not
compared. A block that calls a builtin that reaches the network
(`http_get`, `tcp_connect`, `dns_resolve` and their like) is checked and
not run.

`doc_blocks.txt` lists the blocks that do not:
`<document> <id> <kind> <finding>`, where the kind is `check-error`,
`run-error` or `timeout` and the id is a hash of the text of the block.
The same text twice in one document is one block.

The test fails on a block that fails and is not listed (`NEW`), on a
listed block that passes (`NO LONGER NEEDED`), on a block that fails in
another way than listed (`CHANGED`), and on a line whose block is no
longer in the document (`NO SUCH BLOCK`). A block that is edited has a
new id: it must pass, or be listed again.

Many of the listed blocks are fragments that use names they do not
define. The gate does not tell a fragment from a mistake; a block that is
meant to be read and not run still has a line.

With `FJ_EXAMPLES_BLESS=1` the test writes `doc_blocks.txt` from what the
blocks do now. A new line gets `UNASSIGNED` in place of a finding, which
the tests do not accept.
