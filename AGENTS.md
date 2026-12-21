# Agent instructions for `mrk-style`

<One line: what it does and who calls it.>

<!-- principles:begin general -->
## Principles: general

- **GEN-01 Model meaning in types.** Use a type per concept: a newtype for an
  identifier, an enum where a boolean cannot say the third state, a validating
  constructor, never a pile of primitives that can stand for one another
  (GEN-15). Why: Types are the only documentation a compiler enforces.
- **GEN-02 Errors are values.** Return a result, add context as it propagates,
  and never panic or throw on a path that can fail on input. Validate at the
  boundary; inside the domain, make illegal states unrepresentable. Why: An
  error without context costs the next reader a debugging session.
- **GEN-03 Serialization at the edges.** Parse external input into explicit wire
  types and convert them into domain types; domain types carry no format
  attributes and no framework names. Absent data stays absent, never a zero or
  an empty string that looks like a value.
- **GEN-04 Ordered output is explicit.** Same input, byte-identical output: no
  hash-map iteration where order reaches the output, no timestamps, no
  environment lookups mid-computation. Every ordering states its tiebreaker, and
  the clock is read once at the edge and passed in.
- **GEN-05 A versioned format never downgrades.** When input carries the current
  version's marker, a parse failure is an error; fall back to an older format
  only for input that has no marker at all. Round-trip (`parse(emit(x))`) is the
  contract, and a missing required field fails by name.
- **GEN-06 Report every problem.** Validation collects all findings in one pass,
  in stable order, and reports all of them, not the first. An unknown name or a
  missing reference is an error that names it, never a silent default.
- **GEN-07 Tests are behaviour.** Assert what the command guarantees, not how it
  is implemented, and walk the matrix in a table: every accepted input shape and
  every rejected one, one named case per rule. Feed adversarial inputs (empty,
  malformed, hostile) and assert it returns rather than crashes; no network.
- **GEN-08 Run it before claiming it works.** Run the check script and then the
  real command; a passing unit test is not a working tool. Never report a result
  or a number you did not observe. Why: Evidence is a command and its output.
- **GEN-09 Reuse before reimplementing.** Check the standard library, existing
  dependencies and sibling repositories before writing parsing or format code
  again. When a crate owns the concept, depend on it by tag; a crate for one
  small function is not reuse. Why: A dependency is supply chain.
- **GEN-10 Docs state the present, research keeps the past.** `docs/` describes
  how the code works today, and the code wins on disagreement. `research/` is
  the decision log: options weighed, facts checked, traps found. A missing
  dependency capability goes in `GAPS.md`, worked around here, not forked.
- **GEN-11 One file, one idea.** ~100 lines per file is the target, not a gate:
  split along a real seam, never split a coherent type, never create a file per
  type. Delete what is no longer used; dead code and unused dependencies
  accumulate. Tests live beside their module, out of the implementation file.
- **GEN-12 English in the repository.** Identifiers, flags, file names, comments
  and commit messages are English; Portuguese only in output a Brazilian reads
  or in the conversation with the operator. History is append-only: a bad commit
  is fixed forward, never rewritten.
- **GEN-13 Comments explain why.** A comment states a non-obvious why (a
  measured fact, a quirk, a decision) and never narrates what the next line
  does. When a measurement contradicts an assumption, the fact is recorded where
  the next agent will look for it.
- **GEN-14 Show the diff before the change.** Show the diff before changing a
  file the operator owns. Keep formatting-only commits free of behaviour: the
  formatter runs once over the whole tree, never on just the lines you touched.
- **GEN-15 Enums over booleans.** Prefer an enum, even a two-variant one, to a
  boolean: `Mode::Strict` reads where `true` does not, and a third variant has
  somewhere to land. Keep a boolean only where the name says what `true` means
  and no third state is plausible.
- **GEN-16 Blank line before a block.** Open a new paragraph for a block: a
  blank line before an `if`, `match`, `switch`, loop or nested function, so the
  setup above it reads on its own and the branch starts a new one. Never glue a
  condition to the line that computes it.
- **GEN-17 Name a complex condition.** A long or compound condition becomes its
  own function, named after the condition it tests, so the `if` reads as a
  sentence and the condition is tested directly. A predicate buried inside a
  branch can only be tested through that branch.
- **GEN-18 Pure core, effects at the edge.** Functions that compute take their
  inputs and return a value; the ones that read files, the clock, the network or
  the environment are the edge and pass those values in. Pure functions test
  without a fixture and replay identically.
- **GEN-19 Coverage is a gate.** Measured line coverage (and branch coverage
  where the tool reports it) stays at 100%; 99.8% is the floor. An unreachable
  line carries an explicit exclusion naming why, and a covered line proves it
  ran, not that it is right. Why: Coverage finds the code nobody ran; assertions
  judge the rest.
- **GEN-20 Never weaken a test to pass.** A failing test is a finding, not an
  obstacle: fix the code, or fix the test when the test itself is wrong, and say
  so in the diff. Deleting or loosening a test to make the suite green is a bug
  and is reported as one.
- **GEN-21 Short functions at one level.** A function does one thing at one
  conceptual level and is read in one glance; a high-level step does not inline
  its low-level detail. Its name says what it did, so the caller reads as prose.
  Why: The computer does not care; the next reader does.
- **GEN-22 Default to private.** Every item is private until something outside
  needs it; widen to the module, then the crate, then the public API, one
  deliberate step at a time. Every public name is a promise you now have to
  keep.
- **GEN-23 A name says what it is.** A name says what a value is or what a
  function does: nouns for values, verbs for actions, the language's own casing
  and spelling. A name that needs a comment to be understood is not finished.
- **GEN-24 No nested if.** Never nest one `if` inside another: return early,
  fold the condition into one, match on it, or extract the inner branch into a
  named function. An `if` inside an `if` is a guard clause nobody wrote yet.
- **GEN-25 Inject dependencies, mock nothing.** A function's collaborators
  (clock, client, repository, path) arrive as parameters, supplied by the caller
  or the test. Tests pass a hand-written fake; never patch or mock a module: a
  mock asserts which calls were made, which is how the code works today, not
  what it does. Why: A fake tests behaviour; a mock tests the wiring.
- **GEN-26 Signatures name contracts, not implementations.** Parameters take an
  interface, trait or protocol (a reader, a cache, a clock), never the concrete
  class the code happens to use; the result is the concrete domain type the
  caller now owns. Whoever constructs the object chooses the implementation.
<!-- principles:end general -->

<!-- principles:begin rust -->
## Principles: rust

- **RUST-01 rustfmt and clippy are the gate.** `cargo fmt --all` formats the
  whole tree as one act, and `cargo clippy --workspace --all-targets -- -D
  warnings` stays silent; a warning is work, not noise. Fix the shape, never
  `#[allow]`: the allow hides the next one.
- **RUST-02 Edition 2024 compiles differently.** Edition 2024 fails what
  compiled a release ago: collapse nested `if let` into `if let ... && ...`,
  write `target_os = "macos"`, take over seven parameters as a struct,
  `env::set_var` is unsafe. Trust the compiler over memory.
- **RUST-03 Errors: anyhow at the edge, types inside.** `anyhow` at the binary
  edge only; the domain returns its own error type (usually `thiserror`), saying
  what went wrong in its own words and keeping the source. No `unwrap` or
  `expect` on a path that can fail, and no `Result<T, String>`: it breaks `?` at
  an `anyhow` edge. Narrows GEN-02.
- **RUST-04 Unsafe is forbidden, dependencies are earned.** A library opens with
  `#![forbid(unsafe_code)]`; a pure crate carries zero dependencies; a new
  dependency needs a use that justifies it; unused ones go (`cargo machete`).
- **RUST-05 Dispatch, surface, one module per concept.** `src/main.rs` parses
  and dispatches only; `src/cli.rs` is the clap surface
  (`src/cli/args/<name>.rs` when it grows); one module per concept; assets via
  `include_str!`; tests in `src/<module>/tests.rs`. A test-only wrapper is dead
  code: delete it.
- **RUST-06 Serialization lives on wire types.** `serde` derives live on the
  parse and emit structs at the edge, never on domain types, which carry
  behaviour and no format attributes. Narrows GEN-03.
- **RUST-07 Cargo.toml is a contract.** Edition 2024 and `resolver = "3"`;
  shared dependencies live in the workspace; `rust-version` is a promise to
  whoever builds next: a dependency needing a newer compiler means raising the
  floor or pinning the older version, and the commit says which and why.
- **RUST-08 RustDoc on what is public.** Public functions, types and modules of
  a library carry RustDoc (`#![deny(missing_docs)]`); comments inside explain a
  non-obvious why and never narrate the next line.
- **RUST-09 One check script, the same as CI.** The repository ships one check
  script (`cargo fmt --all -- --check`, clippy `-D warnings`, `cargo test
  --workspace`, plus the size gate if any) and CI runs it. Run that script
  before claiming anything is done.
- **RUST-10 Panics mark bugs, not bad input.** Deny `unwrap` in the crate
  (`#![deny(clippy::unwrap_used)]`; an override carries a comment). Input goes
  through a parse that returns an error, `panic!` marks a violated invariant,
  and the binary maps the result to exit code 0, 1 or 2 (usage).
- **RUST-11 Exploit the type system.** Newtype every identifier and unit of
  measure, carry states in enums with data, validate on construction, and use
  type states for transitions that only go one way. The compiler then rejects
  the wrong call before it is written. Narrows GEN-01.
- **RUST-12 Ownership before clone.** `clone()` is not how the borrow checker is
  satisfied: decide who owns the value, borrow or move it, and clone only where
  a second owner is real (an `Arc` is designed for that). Over-cloning is faking
  a garbage collector; clippy pedantic flags the needless ones.
- **RUST-13 Cargo audit and tree hygiene.** Dependencies are supply chain: run
  `cargo audit` on a cadence, use `cargo tree --duplicates` to collapse
  versions, and remove feature flags nothing uses, because a flag pulls code you
  do not run. Silence an advisory only with a written reason.
- **RUST-14 Compile time is a budget.** A workspace shares one target; a slow,
  rarely-changed crate moves to its own crate; macros and deep generics cost
  compile time; dependencies get `debug = "line-tables-only"` when no debugger
  is attached. Measure the build before guessing.
- **RUST-15 Coverage with llvm-cov.** Coverage is measured with `cargo llvm-cov
  --workspace --all-targets --fail-under-lines 100 --fail-under-functions 100`:
  the gate fails below GEN-19's floor, with regions reported alongside as a
  secondary signal. An unreachable line is an exclusion with a written reason,
  not a missing test.
<!-- principles:end rust -->

## Project notes

<Rules specific to this repository: layout, commands, domain invariants.>
