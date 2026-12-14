# Changelog — `ktav` crate

**Languages:** **English** · [Русский](CHANGELOG.ru.md) · [简体中文](CHANGELOG.zh.md)

All notable changes to the `ktav` crate are documented here. The
format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
this crate adheres to [Semantic Versioning](https://semver.org/) with
the Cargo convention that a minor bump is breaking while pre-1.0.

For the format specification's own history, see the
[`ktav-lang/spec`](https://github.com/ktav-lang/spec) repository.

## [Unreleased]

## [0.9.0]

### Changed

- `to_file` resolves relative paths before serialization and writes via a synced temporary file. New files require hard links. Replacement requires read/write access and a writable directory. Symlinks are refused; concurrent writers and extended metadata are not supported reliably. Serde reports `collect_str` formatting errors; ABI 2 rejects duplicate JSON keys and ambiguous numeric objects.

- **C ABI 2 (0.9 preparation):** add `ktav_edit_value` and `ktav_edit_value_segments` with source/path/replacement-wire byte inputs and the existing output ownership contract. Replacement wire values may be scalars; edit failures use `EditInvalidPath`, `EditNotFound` and `EditUnsupported` in the unchanged ten-field envelope. Source parse/UTF-8 diagnostics retain their 0.9 locations and execute the versioned diagnostic fixtures through both new operations. Native loaders must reject ABI 1. This is not a package release or a binding package-version bump.

- **Breaking in 0.9.0:** `InvalidUtf8` gains `line`/`span`; `UnclosedCompound` gains the opener's `line`. Downstream constructors and exhaustive field patterns must migrate. Direct Rust errors, public envelopes and C ABI source operations share raw-byte locations; UTF-8 spans are non-empty and EOF spans cover the innermost opener through EOF. LF, lone CR, CRLF and BOM offsets are preserved, including `Span::line_col` and envelope `line_text`. The ten-field JSON schema and I/O/writer location rules are unchanged. New regression oracles live only in the draft spec `versions/0.9/tests` and run across source entry points; CI refuses to skip a missing corpus. Version 0.9.0 is in preparation, not published.

- Source editing preserves dotted/inline/block container forms, including deep array edits and empty containers. Expand only the necessary inline wrappers for multiline text, growth past `max(100, original character length)`, or at least four escapes adding 25% overhead. Preserve unrelated branches and comments; retain inline when a lossless block is unavailable. Add exact-output and semantic regressions for both path APIs, Unicode thresholds, escaped siblings and BOM/EOL/EOF.

### Added

- Lossless source edit operations `ktav::edit::{insert_value, remove_value, rename_key}` (and their `*_segments` variants): append a new Object key with an explicit `AlreadyExists` collision error and no hidden overwrites, delete a leaf/subtree/array element while keeping empty ancestors and container forms, and rename an Object member in place preserving order, value and comments. Same path grammar, inline readability thresholds, comment-loss refusals and post-edit semantic verification; invalid sources fail closed with `Unsupported`. Exposed to hosts as six additive, backward-compatible ABI 2 exports — `ktav_insert_value`, `ktav_insert_value_segments`, `ktav_remove_value` (two input buffers, no replacement), `ktav_remove_value_segments`, `ktav_rename_key` and `ktav_rename_key_segments` (UTF-8 literal decoded key); new bindings must require these symbols, and no ABI version is bumped.
- Source-editing API: `ktav::edit::edit_value` accepts an escaped dotted path, and `edit_value_segments` accepts a slice/vector of literal segments. Both replace an existing value without reformatting the document, preserve surrounding bytes and comments, and return a new `String`.
- Context-sensitive object keys and array indexes, `\.`/`\\` path escapes, minimal raw-marker transitions, unchanged-value no-ops and post-edit semantic verification. Typed `EditError` rejects malformed paths, missing targets and unsupported lossless replacements, including whole noncontiguous objects and structural changes that would discard comments.
- Exact-text regression tests and EN/RU/ZH usage examples. No syntax, existing parser/formatter API or package-version change; this feature is not part of the published 0.8.1 crate.

### Performance

- Reserve the edited document's actual output length instead of retaining removed source capacity. No-op and missing-path edits skip the positional tree after validating the original document.
- Write nested inline replacements into one buffer; avoid temporary character vectors and a second copy of parsed textual path segments. Keep semantic verification and byte-preserving behavior. Add short paired benchmarks with separate compilation and an external 15-second process limit.
- The positional pass shares structural classifiers with the parser without constructing unused values or multiline bodies. Verify the edited target and untouched tree without cloning the replacement; render borrowed block compounds without a temporary root wrapper. Preserve validation, writer error paths and byte-for-byte output, with focused regression tests and expanded paired benchmarks.
- Borrow literal path slices and unescaped textual segments instead of copying each segment. Assemble raw-marker prefixes and unchanged replacement bodies directly into the result; render verbatim replacements in one buffer without an intermediate EOL-converted string. Preserve exact output and full semantic verification; measure text and segment paths separately in short paired benchmarks.
- Locate diagnostic line text by reverse terminator search instead of rescanning the document prefix. Probe JSON strings with safe eight-byte operations, bulk-copy unescaped UTF-8, specialize escaped ASCII and retain the Unicode encoder. Allocate reopen-merge child buffers and seen-key storage lazily. Preserve exact bytes and locations; add allocation/escaping regressions and paired runtime benchmarks with one external 15-second limit for the entire process batch.

### Documentation

- Expand README examples for dotted and literal-key paths, mixed arrays, String/Integer identity, multiline unfolding, byte-identical no-op and BOM/CRLF/EOF preservation. Clarify 0.9 byte diagnostics, safe refusal, ABI 2 and standalone pure usage; these additions are not part of published 0.8.1.

## [0.8.1] — 2026-10-21

### Fixed

- Uppercase `0X` / `0O` / `0B` prefixes remain Strings, including signed and inline forms. Strict parsing accepts them as Strings, and formatting no longer rewrites them into numbers. Lowercase numeric prefixes and uppercase hex digits remain supported.
- An explicit root left open at EOF is rejected as `UnclosedCompound` by the owned parser, thin parser and formatter. Closed explicit roots and implicit roots retain their behaviour.
- C ABI source operations report `InvalidUtf8`, not `Message`, with a 1-based line counted over original bytes and a non-empty covering span. C ABI EOF errors with spans obtain the opener line.

### Verification and compatibility

- The pinned spec corpus includes 228 valid and 90 invalid fixtures. Invalid fixtures also exercise the formatter and C ABI; focused tests cover UTF-8 locations.
- Public Rust error variants, exported signatures and C ABI version are unchanged. These are corrections to existing specification requirements, not new language rules.
- **Known limitation:** direct Rust `InvalidUtf8` errors still have `line() == None` and an empty insertion-point span; direct EOF `UnclosedCompound` errors still lack a line. Public `ErrorEnvelope::from_error` preserves those accessor values. Tracked in [#15](https://github.com/ktav-lang/rust/issues/15). The corrected diagnostic locations apply to C ABI source operations; this release does not claim full diagnostic conformance of the direct Rust API.

## [0.8.0] — 2026-09-23

Two things ship together. A decimal with a redundant leading zero no
longer infers a number — `zip: 01234` parses to the String
`"01234"`, not `Integer(1234)` — which changes what a document
means and is why this is a minor bump rather than a patch. Alongside it,
the `cabi` feature turns the six language bindings' private copies of
the C ABI shim into one macro invocation against this crate; that half
is purely additive and off by default, so a default build still pulls no
`serde_json`.

### Changed

- **A redundant leading zero is no longer a number
  ([spec 0.8 § 5.2](https://github.com/ktav-lang/spec/blob/main/versions/0.8/spec.md)).**
  A base-10 digit run whose first digit is `0` with at least one
  further digit — `01234`, `-045`, `00`, `0_7`, and a float's
  integer part in `01.5` and `05e3` — is now a String carrying the
  digits as written. `zip: 01234` was `Integer(1234)`, which
  destroyed a postcode, a phone number or a zero-padded id without
  saying so; it is now `"01234"`. The rule holds at every entry point —
  `parse`, `parse_strict`, `from_str`, the thin event parser and
  the C ABI — and it is confined to base 10: `0`, `0.5`, `0x1A`,
  `0o755`, `0b1010`, `1_000_000` and `+7` still infer numbers
  exactly as before. Canonical output does not move either, because the
  `::` marker keys off § 3.6's grammar, which 0.8 left untouched: the
  String `"01234"` still renders as `zip:: 01234`. Two consequences
  for callers: code that relied on the old coercion must parse the
  String itself, and `parse_strict` no longer reports
  `LossyScalar` for these forms, since nothing is lost any more.

- **`spec-version` metadata moves to `0.8.0`, and the pinned
  `spec` submodule with it.** The suite now runs the 0.8 conformance
  corpus: 223 `valid/`, 74 `invalid/`, 5 `unrepresentable/`, 4
  `parseable-unrepresentable/` and 13 `strict-lossy/` fixtures —
  the exact counts § 8.5's `manifest.json` declares, loaded and
  checked before any fixture is enumerated. The rule above is pinned by
  `valid/numbers/integer/leading_zero_is_string` and
  `valid/numbers/float/leading_zero_is_string`, which carry both sides
  of the boundary in one document each, so every implementation is held
  to it and not just this one.

- **`ktav_version()` now reports this crate's version, not the
  binding's.** Each binding's private shim used to return its own
  package version; the shared macro cannot know it. The number a host
  reads therefore changes meaning, and constants such as a binding's
  `LIB_VERSION` become stale without any error.

  This is the honest reading — the native library *is* `ktav` — but
  it removes the check those constants were performing. Use
  `ktav_abi_version()` for that instead: it answers "is this library
  the shape I was built against", which is the question a loader
  actually has, and it does not move on every release.

### Added

- **`ktav::cabi` and the `declare_cabi!` macro** — the shareable
  half of the C ABI shim: the tagged `WireValue` decode (ordered
  maps, lossless integers of any size), the seven document operations
  `loads`, `loads_strict`, `dumps`, `dumps_force_strings`,
  `emit_canonical` and the new `format` and
  `canonical_from_source`, and envelope encoding for every failure,
  including the non-`ktav` ones. The module contains no
  `extern "C"`: symbols defined in a dependency rlib are not
  guaranteed to survive into a downstream cdylib. The macro expands the
  ten `#[no_mangle]` symbols into the calling crate instead, where
  export is guaranteed by construction.

- **`ktav_abi_version()` and `ktav::cabi::ABI_VERSION`** — the
  version of the exported ABI *shape* (starts at 1), so a host that
  picks up a stale native library refuses to load instead of corrupting
  memory. The crate version changes every release; the ABI shape almost
  never.

- **`ktav::cabi::library_file_name` and `docs/CABI.md`** — the
  artifact naming convention that the `php`, `csharp` and
  `golang` loaders each derived independently
  (`ktav_cabi-windows-amd64.dll`,
  `libktav_cabi-darwin-arm64.dylib`, …, the `$KTAV_LIB_PATH`
  override), written down once, executable, and pinned by tests.

- **A load test for the whole surface** — a fixture cdylib whose
  body is one `declare_cabi!()` invocation, built and dlopened by the
  suite; all ten exported symbols resolve through `libloading`, and
  `ktav_abi_version`, `ktav_loads`, `ktav_format` and
  `ktav_canonical_from_source` are called for real.
  The wire round-trip runs over the conformance corpus: 223
  `valid/` fixtures keep their `Value` across `loads` ->
  `dumps`, and 223 canonical byte oracles match `emit_canonical`
  through the wire.

- **`ErrorEnvelope.message` — the error's `Display` rendering,
  verbatim.** The envelope now has ten fields; `message` is appended
  last, so the nine that shipped in 0.7.1 keep their positions, and it
  is the only field that is never `null`. It exists because the other
  nine are structured data and none of them is prose: a binding that
  wanted an exception message had to assemble one itself, and five of
  them did — Go, Java, PHP, C# and JavaScript each invented a different
  layout, and none matched what the crate and the PyO3 binding already
  printed for the same input. Hosts surface this field as-is.

### Fixed

- **`ErrorEnvelope.body` now carries the payload of
  `Error::Message` and `Error::Syntax`.** It was always `null`
  for these two classes. That broke under the C ABI's uniformity rule:
  non-`ktav` failures travel as `Message`, and a caller would have
  received `{"error":"Message"}` plus eight nulls instead of the
  diagnostic. No shipped consumer can regress — the envelope has never
  shipped in any binding.

### Performance

Measured with callgrind instruction counts, not wall-clock benchmarks —
criterion's confidence intervals were noise-dominated on this host even
under CPU-affinity restriction, while callgrind counts are deterministic
per input regardless of what else the machine is doing
(`examples/callgrind_writers.rs`, run under valgrind in WSL). Per call,
before → after: `emit_canonical` −40%, `render` −36%,
`to_string_force_strings` −57%, `format_str` −25%. Each figure holds
flat across three orders of magnitude of document size — the signature
of removed per-node work, not a shifted constant — and `parse` itself
is untouched (agrees to 0.002%).

- Every writer opened by walking the whole `Value` through
  `check_representable` before emitting a byte, even though each writer
  already discards its buffer on rejection by construction — that
  guarantee comes from assembling into a local buffer, not from the
  pre-pass. The check now happens at the point of emission, and the
  cold path re-walks only to name the offending key once a rejection
  has already happened.
- The formatter paid the most: `emit_formatted` materialised an entire
  throw-away `Value` tree — a fresh map per object, every key and
  scalar cloned — purely to hand `check_representable` an argument of
  the right type. That tree is now built only after a failure.
- `to_string_force_strings` no longer deep-clones the document; a
  `force_strings` flag reaches the leaf emitters directly.
- `benches/emit.rs` adds the criterion coverage `emit_canonical`,
  `render` and `to_string_force_strings` never had.

## [0.7.1] — 2026-09-16

Implements [Ktav 0.7.1](https://github.com/ktav-lang/spec/blob/main/versions/0.7/spec.md),
released 2026-09-16. That specification change is
editorial — § 8.5 and a machine-readable corpus manifest — and asks
nothing new of a parser or a writer: every 0.7.0 document parses to the
same Value and every canonical rendering is unchanged byte for
byte. What this release adds is the tooling that verification story leans
on, plus one conformance fix.

`spec-version` metadata moves to `0.7.1` and the pinned `spec`
submodule moves to the 0.7.1 release commit, so the conformance corpus
this crate is tested against is the released one.

### Added

- **`ErrorEnvelope` — one JSON object for every structured error**,
  parse-time and writer-time alike. Nine fields, always all nine, in a
  fixed order: `error`, `reason`, `line`, `line_text`, `span`,
  `path`, `body`, `canonical`, `spec_section`. Absent information is
  an explicit `null`, never an omitted key, so a consumer in any
  language can read every field positionally without negotiating a
  schema first. `path` is an
  array of exact decoded key segments, never a joined string: a key
  literally named `a.b` is one segment and cannot be confused with a
  two-segment path. Build it with
  `ErrorEnvelope::from_error(&err, source)`, render it with
  `to_json()` or `push_json()`. No serde dependency is involved and
  every string is escaped per RFC 8259.

- **`format_str` — a comment-preserving formatter.** It normalises a
  document's structural spelling to what `emit_canonical` produces,
  interleaved with the trivia the canonical writer drops. Every comment
  survives verbatim. Blank lines survive as a grouping hint, but a run
  of two or more collapses to one and blank padding just inside a
  bracket is dropped — which is what makes the transform a fixed
  point. Key order is never changed: canonical form has no
  sorting rule (§ 5.9), and reordering keys would make review diffs
  worse, not better. For a document with no comments *and no
  blank lines*, `format_str` equals `emit_canonical` of its parse.

- **`ktav-fmt` — an optional command-line formatter**, behind the
  `cli` feature. The repository shipped no binary at all before this
  release.

  ```text
  cargo install ktav --features cli

  ktav-fmt <file>...           format each file in place
  ktav-fmt --stdout <file>     print the result, leave the file alone
  ktav-fmt --check <file>...   exit non-zero if a file is not formatted
  ktav-fmt -                   read one document from stdin
  ```

  Three flags, parsed by hand: a CLI argument crate is the one place a
  new runtime dependency might have been defensible, and with three
  flags it is not.

  It is off by default deliberately. This repository publishes to
  crates.io and attaches no prebuilt binaries, so an unconditional bin
  target would commit the default install surface to a tool only
  Rust-toolchain owners can reach — while every binding exposes the same
  formatter natively and editors go through `ktav-lsp`.

### Fixed

- **Root-kind detection used a narrower whitespace set than § 3.3.** A
  first-line pair whose `:` separator was followed by a § 3.3
  whitespace code point other than space or tab — U+00A0, for
  instance — was not recognised as opening an Object root. § 3.3 freezes
  twenty-five code points and states outright that there is no separate,
  narrower "structural" whitespace concept; the predicate used two. One
  predicate feeds all three parsers, so the fix reaches every one of
  them.

- **Raw key validation measured escape sequences as two bytes.**
  `\uXXXX` (§ 3.7.1) is six bytes and a surrogate pair twelve;
  `is_valid_key` and `check_quoted_key` now advance by the real
  escape length instead of a blind `i += 2`. Observable behavior is
  unchanged — `u` and the hex digits are never structural bytes — but
  the correctness no longer rests on that coincidence.

## [0.7.0] — 2026-09-10

Implements [Ktav 0.7.0](https://github.com/ktav-lang/spec/blob/main/versions/0.7/spec.md),
released the same day. `spec-version` metadata moves to `0.7.0` and the
pinned `spec` submodule moves to the 0.7.0 release commit, so the
conformance corpus this crate is tested against is the released one.

### Breaking

- **`( … )` stripped multi-line strings now strip trailing whitespace
  from every content line** (§ 5.6), matching what the form already did
  to leading whitespace. Previously trailing whitespace survived
  byte-for-byte, which meant an editor's "trim on save" could silently
  change string content. `(( … ))` is unaffected and stays verbatim on
  both edges — use it when trailing whitespace is significant.
- **A recognised escape sequence forces String classification**
  (§ 3.7 / § 5.2). A body written as `\u0031` decodes to `1` but stays a
  String — the escape is evidence of intent, so the decoded text is no
  longer re-classified as a number or keyword.
- **Whitespace is the frozen 25-code-point § 3.3 set everywhere**, with
  no delegation to a host-language Unicode predicate. Key-segment
  trimming widens from ASCII-only to that same set (§ 4), so two keys
  differing only by a non-ASCII whitespace character at a trimmed edge
  now collide as one key.
- **Integers outside the i64 domain are String, including through
  `ser::to_value`.** The parser's Integer domain has always been i64
  (§ 5, § 5.2 rule 13); the serde bridge used to produce a wider
  `Value::Integer` that changed variant and canonical bytes on the very
  next round-trip. `to_value` now yields `Value::String` for a `u64`,
  `i128` or `u128` outside i64 — the same `Value` parsing that literal
  would give. In-range values are unchanged.

### Added

- **Leading BOM handling** (§ 3.1): exactly one leading U+FEFF is
  skipped if it is the document's first code point; the canonical writer
  never emits one. A U+FEFF anywhere else is ordinary content.
- **Quoted keys** (§ 5.3.3): quote-aware key and compound scanners, the
  0.7 escape table with quoted-segment validation and decoding, and the
  § 5.9.10 canonical key-form selection and re-escape recipes in every
  writer. The thin event path strips quoted-key delimiters.
- **`\uXXXX` escapes** decoded in values and in keys (§ 3.7.1), with
  `BadEscapeSequence` diagnostics for lone and mismatched surrogates.
- **Root Array documents** across the serde root serializer and both
  parsers, with the § 5.9.6 / § 5.9.12 Array-root first-item safeguards
  in every writer.
- **Writer-side representable-value rejection** (§ 5.9.0) with reason
  codes on all three writer surfaces.
- **`InvalidUtf8`** as a distinct error category carrying a byte offset,
  on the byte-boundary surface (§ 6.15); **`UnterminatedQuotedKey`**
  (§ 6.16) for an unclosed quoted key.
- **`i128` / `u128` support in both deserializers.** They serialized
  correctly before but could not be read back: serde's default methods
  reject those types outright unless overridden. Both the owned and the
  thin path now parse the digits exactly, with no 64-bit or `f64` hop.
- Conformance runner extended to the 0.7 corpus, including its
  `unrepresentable/` and `parseable-unrepresentable/` categories.

### Fixed

- **`ser::to_value` now stores the payload the parser would store.**
  Float payloads carried a text-literal `.0` mantissa (`1.0e100` where
  the parser stores `1e100`), and `f32` went through ryu's f32
  thresholds rather than the f64 ones the parser uses (`0.000001` vs
  `1e-6`). A document built with `to_value` therefore stopped comparing
  equal to itself after `render`/`emit_canonical` + `parse`. Numeric
  bits and canonical output were always correct; only the stored
  representation disagreed.
- **Typed map keys behave identically through both read APIs and both
  write APIs.** `from_str` and `de::from_value` disagreed about numeric,
  `bool`, unit-enum and newtype keys; `to_string` and `ser::to_value`
  produced different key *names* for the same value (`1` vs `1.0`) and
  accepted different key types. Both sides now share one policy. Keys
  wrapped in `Some(...)` were accepted by the writers but rejected by
  both readers — they round-trip now, and a key literally named `null`
  stays the string `"null"` rather than becoming `None`.
- **Inline-compound scanning**, across many edge cases surfaced by the
  0.7 conformance corpus and the review series: quote tracking keyed to
  the correct scope, quotes in a value no longer shielding a structural
  closer, mid-scalar openers treated as literal bytes, raw scalars
  terminating at any unescaped closer, per-scope raw closers and scope
  restore, comma key-context derived from the active scope, EOF after a
  whitespace skip, and a bracket in an inline-key position reported as
  `InvalidKey` rather than a phantom compound error.
- **§ 5.6 dedent measures the common prefix in § 3.3 code points, not
  bytes**, through a single shared prefix scan subtracted per non-blank
  line.
- **§ 5.3.2 dotted-key re-entry** in the thin event parser, plus
  compound child-path registration and merge frames for bare compound
  openers.
- **`i64::MIN` is represented exactly** from a negative prefixed integer
  literal.
- Empty root tuple-variant names are rejected by the serde text
  serializer.

### Performance

No timing figures are claimed for this release — the work below was
driven by source-level analysis and allocation counters, not benchmarks.

- Inline compound boundaries are computed once and reused through an
  `InlineBounds` memo; the three inline scanners are one shared state
  machine; `ScopeFrame` packs into a single byte.
- The thin path scans inline compounds straight into events instead of
  building an owned `Value` detour, stages inline arrays as flat event
  blocks, and registers child paths in one pass through a shared
  path-node index.
- Decoders borrow when there is nothing to unescape.
- The § 5.6 prefix scan is taken lazily over an iterator, and the
  canonical multi-line body is no longer split and rejoined.
- Map key names are written straight into the inline-capable `Scalar`,
  including through `collect_str` (`Display` and `fmt::Arguments` keys);
  a short key name no longer allocates a temporary `String`. On the read
  side an inline key is handed over as a slice, while an existing heap
  buffer is still moved into the target rather than copied.
- The i64-domain check for integers is a native range comparison instead
  of formatting and re-parsing the decimal text.

### Notes

- MSRV stays `1.71`. Dependencies are unchanged.
- Seventeen rounds of independent implementation review against spec
  0.7.0 are archived under `docs/reviews/`; every finding is either
  fixed here or explicitly recorded there as a profiling candidate.
- The published tarball no longer carries the vendored spec
  corpus, the internal review notes or the documentation generator:
  1,715 files (1.4 MiB compressed) down to 188 (403 KiB). Nothing that
  the library needs to build was removed — run the conformance suite
  from a git checkout, where nothing is excluded.

## [0.6.4] — 2026-08-23

### Fixed

- **Strict parsing now accepts the canonical notation emitted by the
  writer for Float values.** Scientific forms such as `1e-3`, `1.5e-3`,
  `-1e-3`, and `1e7` are compared against the § 5.9.8 writer policy,
  while the stored value remains the same Ryu form used by ordinary
  `parse()`.

### Changed

- The crate is released as `0.6.4` and pins the conformance specification
  to `0.6.4`.
- The `ktav-lang/spec` submodule is pinned to the matching 0.6.4
  specification commit, including the float notation-boundary fixture.

## [0.6.3] — 2026-08-23

### Fixed

- **Keys accept all ten § 3.7 escape sequences, not three.** § 3.7 / § 4
  define `\\`, `\,`, `\}`, `\]`, `\{`, `\[`, `\n`, `\r`, `\.`, `\:` as
  valid in a key; only `\\`, `\.` and `\:` actually worked. `a\,b: 1`
  and the six other forms were rejected with `InvalidKey`. The cause
  was ordering: the key was escape-decoded first, then re-validated,
  and validation blanket-rejected `,` `{` `}` `[` `]` `LF` `CR` in the
  decoded bytes without distinguishing a byte that arrived through a
  legitimate escape from one written raw. Validation now runs on the
  raw (pre-decode) segment, so raw structural bytes stay rejected while
  their escaped forms pass ([#7](https://github.com/ktav-lang/rust/issues/7)).
- **The event parser and the tree parser no longer disagree on keys.**
  `src/thin/event_parser.rs` carried its own copy of the key check with
  the same post-decode bug, plus a second divergence of its own: it
  omitted `LF`/`CR` from the forbidden set, so `parse()` and
  `from_str::<T>()` already accepted different key sets. The duplicate
  is gone; both front ends now share one validator.
- **The writer emits the full escape set.** `push_escaped_key_segment`
  escaped only `\\`, `.` and `:`, so a `Value` built through the API
  (rather than parsed) with a key containing `,` `{` `}` `[` `]` `LF`
  or `CR` serialised to a document that did not parse back — on all
  three writer surfaces, which share the helper (`emit_canonical`,
  serde `to_string`, `render` / `to_string_force_strings`). `(` and `)`
  are deliberately left alone: § 3.7 defines no escape for them, so a
  key containing one stays unrepresentable
  ([#5](https://github.com/ktav-lang/rust/issues/5) covers refusing
  those explicitly, on the `0.7` branch).

Non-breaking: every input that parsed before still parses to the same
`Value`, and the writer output only changes for keys whose previous
output did not parse at all.

### Changed

- The pinned `ktav-lang/spec` submodule now carries conformance
  fixtures for the seven previously-untested escapes, four negative
  fixtures pinning the boundary (raw `{` / `}` still `InvalidKey`;
  `\(` / `\)` still `BadEscapeSequence`), and the § 5.9.3 wording fix
  for the empty-compound root wrap
  ([spec#6](https://github.com/ktav-lang/spec/issues/6),
  [spec#4](https://github.com/ktav-lang/spec/issues/4)). The suite goes
  from 102 valid / 31 invalid to 110 valid / 35 invalid.

## [0.6.2] — 2026-08-19

### Added

- `parse_strict()` — opt-in strict parse mode that rejects **lossy
  scalars**: values whose lexical form differs from the canonical form
  of the number they would be inferred as (`1.10` → `1.1`, `01234` →
  `1234`, `+7`, `0x1A`, `0o755`, `1_000`, `5e3`). The default `parse()`
  silently canonicalises such values, so a round-trip rewrites the
  document with no diagnostic; strict mode surfaces them instead, and
  the message names both forms and suggests the two fixes (append `::`
  to keep a String, or write the canonical number). Documents accepted
  by `parse_strict()` produce exactly the same `Value` tree as
  `parse()`.
- `ErrorKind::LossyScalar { line, body, canonical, span }` — the new
  strict-mode-only error variant, wired into `ErrorKind::line()` /
  `ErrorKind::span()`. `ErrorKind` is `#[non_exhaustive]`, so this is
  an additive change.

Behaviour of `parse()`, the serde path (`from_str`) and the C ABI is
unchanged; the serde event path has no strict variant yet.

### Changed

- **MSRV raised from 1.70 to 1.71.** Not a choice of ours: `serde_core`
  requires `serde_derive = "=1.0.229"`, and that release (2026-07-18)
  declares `rust-version = 1.71`. Since a library does not ship its
  `Cargo.lock`, a 1.70 user could no longer build this crate anyway —
  the manifest now states what is actually required.

Thanks to [@chappihappymeal](https://github.com/chappihappymeal) for
reporting the issue and contributing the implementation
([#1](https://github.com/ktav-lang/rust/issues/1),
[#2](https://github.com/ktav-lang/rust/pull/2)).

## [0.6.1] — 2026-06-05

- Docs: rewrite all README examples to spec 0.6 syntax (bare numbers instead of removed `:i`/`:f` markers; `##` comments instead of `#`).

## [0.6.0] — 2026-06-01

Implements Ktav specification 0.6.0. Adds **key escaping**: keys now
process the §3.7 escape set, and two new escapes — `\.` and `\:` —
allow literal dot/colon characters inside a key segment.

### Breaking

- A literal backslash in a key now requires `\\`. Previously the
  parser treated `\` in a key as an opaque content byte (no escape
  processing). Source files that contain a single `\` in a key must
  double it to keep the same key bytes. Backslashes in values are
  unchanged.

### Added

- Escape table grows from 8 to 10 sequences: the existing eight
  (`\\`, `\,`, `\}`, `\]`, `\{`, `\[`, `\n`, `\r`) plus the two new
  key-oriented ones — `\.` (literal dot in a key segment, does NOT
  split the dotted path) and `\:` (literal colon, does NOT act as the
  pair separator). The two new escapes are valid (redundant) in value
  contexts too.
- The escape-aware key scanner now treats the **first unescaped** `:`
  (or `::`) as the pair separator and splits dotted paths on
  **unescaped** `.` only. Inline-compound keys (`{a\.b: 1}`) follow
  the same rules.
- Render path re-escapes `\`, `.`, `:` in every emitted key segment,
  guaranteeing parse → render → parse identity for keys containing
  literal dots or colons.
- Zero-copy event path keeps borrowing the source slice for a key
  segment that has no `\`; segments with escapes are decoded into the
  bump arena so the event's `&'a str` lifetime is preserved.

### Errors

- `\X` in a key with `X` not in the ten-escape set is now a
  `BadEscapeSequence`. `\.` and `\:` are no longer `BadEscapeSequence`
  in any context.

## [0.5.0] — 2026-05-28

Implements Ktav specification 0.5.0. This is a breaking release:
the parser, serializer, and Value model are rewritten for the new
language semantics.

### Breaking

- Typed markers `:i` and `:f` removed. Numbers, booleans, and `null`
  are inferred from the lexical form (spec §§ 3.6, 5.2).
- Comments use `##` (line-start only). A single `#` byte is content.
- Bare `port: 8080` is now `Integer(8080)`, not `String("8080")`.
  Write `port:: 8080` to keep a String.
- Lone `{` / `[` on the first content line opens a multi-line root
  Object / Array (spec § 5.0.1 rules 4–5). The 0.1.1 JSONL-style
  semantic is removed.
- `Float` Values no longer carry the textual form; canonicalised via
  `ryu`.
- Key segments are trimmed of leading/trailing whitespace (spec § 4).
- Line terminators are `LF`, `CR`, or `CR LF`; `CR` is never a
  content byte.
- `ErrorKind::InlineNonEmptyCompound` and `InvalidTypedScalar` are
  deprecated (`#[doc(hidden)]`); the parser no longer emits them.

### Added

- **Inline compounds** `{k: v, …}` / `[i, …]` (spec § 5.8) with
  trailing comma, mid-value brace literal (§ 5.8.5), and nesting
  depth limit of 128.
- **Eight escape sequences** in inline scalars: `\\`, `\,`, `\}`,
  `\]`, `\{`, `\[`, `\n`, `\r` (spec § 3.7).
- **Number literal grammar** — `0x`, `0o`, `0b`, decimal, underscore
  separators; i64 overflow falls back to String (spec § 3.6).
- **`emit_canonical()`** — spec § 5.9 normative writer output,
  byte-deterministic across implementations.
- **`src/parser/inline.rs`** — inline-compound parser.
- **`src/render/canonical.rs`** — canonical writer.
- New error variants: `UnterminatedInlineCompound`,
  `MalformedInlineCompound`, `BadEscapeSequence`,
  `OrphanLineAfterTopLevelInline`.
- Triple-test conformance harness (`tests/spec_conformance.rs`):
  93 valid + 31 invalid fixtures from `spec/versions/0.5/tests/`.
- Parser fast-paths: plain-decimal integers, no-underscore floats,
  ryu-reuse, first-byte fast-reject, LF-only line splitting,
  pre-sized Bump arena.

### Changed

- License: `MIT` → `MIT OR Apache-2.0`.
- Spec submodule pinned to `v0.5.0` (`4d0a8aa`).
- Doctests disabled (`[lib] doctest = false`); examples remain as
  `text` blocks in doc comments.

## [0.3.1] — 2026-05-10

Backward-compatible feature release tracking spec 0.1.1.

### Added

- **Top-level Array support** (spec § 5.0.1, added in spec 0.1.1) —
  a document whose first content line has an array-item shape
  (bare scalar, `:: text`, `:i 42`, `:f 3.14`, lone `{` / `[`, or a
  multi-line opener `(` / `((`) is now parsed as a root-level
  `Value::Array`. Previously the root was always `Value::Object`,
  so a bare scalar at line 1 errored as `MissingSeparator`.
  Empty / comments-only documents still default to an empty Object
  (preserves 0.3.0 behaviour).
- **`ktav::to_string_force_strings(value)`** — render any `Value`
  with every scalar coerced to a String. Typed integers (`:i`),
  typed floats (`:f`), booleans, and null are flattened to their
  textual form; compounds preserve their structure. The output
  round-trips back through the parser as the same set of String
  scalars. Useful for "everything is a string" dumps for downstream
  consumers that don't understand typed markers, or for diff-
  friendly canonical text.
- New `Render` exit point: `render` accepts both Object and Array
  top-level values (top-level Arrays render as bare item-per-line,
  no `[...]` brackets).

### Compatibility

Strictly additive. Every document valid under 0.3.0 stays valid
under 0.3.1 and produces the same `Value`. Only inputs 0.3.0
rejected as `MissingSeparator` (bare-scalar first lines) are now
accepted as Arrays. The error variants and their spans are
unchanged for the Object path.

The parser, render, thin event-parser, and thin event-deserializer
all honour spec § 5.0.1 consistently — `parse`, `parse_events`, and
`from_str` agree on the root kind for any given input.

## [0.3.0] — 2026-05-08

Minor release with one breaking parser strictness change, a
diagnostic-range fix, and hot-path micro-optimisations on the
typed-deserialize path.

### Fixed

- `ErrorKind::DuplicateKey` and `ErrorKind::KeyPathConflict` now carry
  the span of the **offending key**, not the closing `}` / `]` of the
  compound that would have been assigned to it. Previously, when the
  conflict was detected on `attach_child_value` (e.g. `value: { ... }`
  duplicating an earlier `value: ...`), the saved span pointed at the
  closing brace because that's the position the parser had at hand at
  the moment of detection.

  The parser now stores the key's own span (`pending_key_span`) on the
  parent frame when a compound is opened, and reuses it when the
  compound closes and the value is attached. Editors / IDEs that draw
  diagnostic underlines from `Span` now point at the key.

  This is a fix for a span value, not an API change — `ErrorKind`
  shape is unchanged.

### Changed (breaking — parser strictness)

- `key: (value)` and `key: ((value))` now error with
  `ErrorKind::InlineNonEmptyCompound { body: "paren-string" }`.
  These shapes used to be accepted as plain string scalars `(value)`,
  but they are visually indistinguishable from multi-line openers and
  would confuse readers. The raw-marker form `key:: (value)` remains
  valid and is the canonical way to encode such literals. The
  ktav-lsp formatter auto-rewrites the legacy form on save.

### Optimised (no API change)

- `render::render` pre-sizes the output `String` with a recursive
  `estimate_size(value)` to skip the doubling reallocations that
  `push_str` chains would otherwise trigger on multi-KiB outputs.
- `EventCursor::peek` / `next` use `unsafe get_unchecked` for
  bounds-elision on the hot path; the parser's well-formed-stream
  invariant guarantees `pos < len()` on every call. Falls back to
  `None` when the invariant is violated, so malformed inputs remain
  safe — the unsafe path is a pure branch elision win.
- `MapAccess::next_key_seed` folds redundant `peek + next` into a
  single `next` (both branches consume the cursor anyway).
- Event `BumpVec` capacity hint raised from `text.len() / 8 + 16`
  to `text.len() / 4 + 64`. The previous hint underestimated the
  ~1-event-per-5-bytes density on synth fixtures and triggered
  8–10 realloc-copy steps inside the bump arena on a 500 KiB doc.

### Experiment (reverted)

- A streaming-deserializer refactor (parse on demand, no whole-doc
  `Vec<Event>`) was implemented and tested — all 404 tests passed,
  but parse_to_struct regressed 15–60 % vs. the existing cursor on
  this hardware. Cause: the cursor walks a contiguous slice with
  one monotonic branch the predictor nails 100 %, while streaming
  interleaves parser state-machine work with deserializer work and
  blows the predictor. The streaming code was removed; the
  `EventSink<'a>` trait introduced for the experiment survives in
  `event.rs` as harmless generic infrastructure (zero cost when
  used only with `BumpVec`).

## [0.2.0] — 2026-05-07

Minor release with two breaking output / validation changes:

### Changed (breaking)

- **Multi-line strings emit indented stripped form `( ... )` by default**,
  not verbatim `(( ... ))`. Verbatim is still produced as a fallback when
  the content has its own leading whitespace (which the parser-side
  dedent would clobber) or contains a sole-`)` line that would close the
  stripped form prematurely. Code that compares `to_string` /
  `render` output byte-for-byte to a baked-in `((...))` literal needs to
  be updated. Round-tripping (`parse(to_string(v)) == v`) is unchanged.

      // Before (0.1.5):
      // body: ((
      // line1
      // line2
      // ))
      //
      // After (0.2.0):
      // body: (
      //     line1
      //     line2
      // )

  Both `Value` → `render::render(&value)` and `T: Serialize` →
  `ser::to_string(&t)` paths are updated consistently.

- **Typed-float marker `:f` now accepts integer literals.** The mantissa's
  decimal point is **optional**: `:f 42` is valid (parsed as `42.0`),
  matching the JSON / TOML / YAML convention that integer literals
  coerce to floats. `:f 1.` (no fractional digits) and `:f .5` (no
  integer part) remain invalid. Code that depends on `:f 42` raising
  `InvalidTypedScalar` needs to be updated.

### Spec

- `spec/versions/0.1/tests` fixture `typed_float_without_decimal` moved
  from `invalid/` to `valid/typed_float_integer_body` to reflect the new
  semantics. Spec submodule synced.

## [0.1.5] — 2026-05-01

Major release: structured errors with byte-offset spans, public
event-based parser API, `#[non_exhaustive]` retroactively applied to
the error enums for forward-compatibility.

### Added

- `ErrorKind` enum (10 spec-defined variants + `Other`) with byte-offset
  `span: Span` on every variant, exposing `(line, column, kind)` directly
  to downstream consumers without regex-parsing the formatted message.

      pub enum ErrorKind {
          MissingSeparatorSpace { line, column, marker, span },
          InvalidTypedScalar    { line, marker, body, span },
          DuplicateKey          { line, key, span },
          KeyPathConflict       { line, path, kind: ConflictKind, span },
          EmptyKey              { line, span },
          InvalidKey            { line, key, span },
          UnclosedCompound      { kind: CompoundKind, span },
          UnbalancedBracket     { line, expected: CompoundKind, found: char, span },
          InlineNonEmptyCompound{ line, body, span },
          MissingSeparator      { line, span },
          Other                 { line: Option<u32>, message, span },
      }

- `Error::Structured(ErrorKind)` variant on the existing `Error` enum.
- `pub struct Span { start: u32, end: u32 }` with `Span::new`,
  `Span::EMPTY`, `slice(input)`, and `line_col(input)` (1-based line,
  0-based byte column — multi-byte UTF-8 aware via tests pinning
  Cyrillic and 🦀).
- `Error::line() -> Option<u32>` and `Error::span() -> Option<Span>`
  convenience accessors covering every variant.
- `pub mod thin` — public event-based parser API:
  `ktav::parse_events(input, callback)` invoking the supplied
  `FnMut(ParseEvent<'_>)` for each event borrowed from the input.
  `ParseEvent` is a `#[non_exhaustive]` enum with 10 variants
  (`Null`, `Bool`, `Integer`, `Float`, `Str`, `Key`, `BeginObject`,
  `EndObject`, `BeginArray`, `EndArray`). The internal bumpalo arena
  stays private — the public API does not leak the arena type.
- Crate-level runnable doctest in `src/lib.rs` demonstrating both
  `Error::Structured` matching with `Span::slice` and the
  `parse_events` callback shape.
- Six new top-level test files:
  `tests/error_format.rs` — Display-string regression net (canonical
  pinning for the 7 categories that LSP / bindings rely on);
  `tests/structured_errors.rs` — variant identity + (line, span) byte
  ranges per spec invalid fixture;
  `tests/error_spans.rs` — span byte-range semantics + `Span::slice`
  and `Span::line_col` edge cases (UTF-8 multi-byte, char-boundary
  rounding);
  `tests/error_accessors.rs` — every `Error` variant tested for
  `line()` / `span()` returning `Some` / `None` as documented;
  `tests/non_exhaustive.rs` — wildcard-arm reachability proof for
  `Error` and `ErrorKind`;
  `tests/thin_public.rs` — event sequencing, nested compounds, marker
  items, error propagation, borrow contract.
- Synthetic Criterion benchmarks under `benches/` covering parse
  perf at small_1k / medium_50k / large_500k workloads on both
  success and error paths. Baseline numbers in `bench-baseline.md`.

### Changed

- `#[non_exhaustive]` retroactively applied to `Error`, `ErrorKind`,
  `ConflictKind`, and `CompoundKind`. Future variant additions are
  no longer breaking changes for downstream `match`-ers, who must
  now include a `_ =>` arm.
- The parser no longer constructs `Error::Syntax(format!(...))` at any
  internal call site (~37 sites refactored to `Error::Structured`).
  A regression guard test
  (`parser_no_longer_emits_legacy_syntax_variant`) runs 12 invalid
  inputs and fails CI loudly if anyone reintroduces the legacy
  variant inside `src/`.
- `parser/parse_str.rs` replaces `str::lines()` with a manual
  byte-walking loop maintaining a cumulative `line_start` counter
  so byte-offset spans can be computed at every error site without
  rescanning. `thin/event_parser.rs` mirrors the same plumbing on
  the zero-copy path.
- `Display for ErrorKind` is byte-identical to the strings the parser
  previously formatted into `Error::Syntax(...)` for the seven
  pre-existing categories — the contract that lets every existing
  string-based caller keep working unmodified during the
  ecosystem-wide migration tracked in
  [`STRUCTURED_ERRORS.md`](../STRUCTURED_ERRORS.md).
- Three formerly-`Other` shapes promoted to named `ErrorKind` variants:
  `UnbalancedBracket` (stray closer / shape mismatch),
  `InlineNonEmptyCompound` (`x: {foo}` — spec § 6.7),
  `MissingSeparator` (line with no `:`). After this promotion, `Other`
  contains only parser-internal invariants that no spec invalid
  fixture can trigger.

### Performance

`cargo bench --bench parse -- --quick` against the 0.1.4 baseline:

|                                | 0.1.4 baseline | 0.1.5  | Δ      |
|--------------------------------|----------------|--------|--------|
| `parse_synth/small_1k`         | 16.1 µs        | 16.0 µs| −0.6 % |
| `parse_synth/medium_50k`       | 896 µs         | 663 µs | −26 %  |
| `parse_synth/large_500k`       | 9.49 ms        | 9.27 ms| −2.3 % |
| `parse_synth_error/small_1k`   | 7.5 µs         | 7.2 µs | −4.0 % |
| `parse_synth_error/medium_50k` | 340 µs         | 346 µs | +1.8 % |
| `parse_synth_error/large_500k` | 4.47 ms        | 4.50 ms| +0.7 % |

Net: zero success-path regression. Error-path slightly faster — the
new `Display` impl constructs the formatted string lazily at
`.to_string()` time, whereas the prior `format!(...)` allocated a
`String` at every error site eagerly. The cumulative-byte counter
that powers spans is statistically free.

### Notes

- `Error::Syntax(String)` is preserved for backward compatibility —
  the public API stays deny-no-old-callers. Removal is deferred to
  ktav 1.0.
- Test count: 332 (0.1.4) → 391 (+59) plus 1 new doctest.
- The cabi/binding migration to consume `ErrorKind` over the FFI
  boundary is tracked separately in
  [`STRUCTURED_ERRORS.md`](../STRUCTURED_ERRORS.md) and ships as a
  coordinated ecosystem 0.2.0.

### SemVer note

Adding `#[non_exhaustive]` to a previously-unmarked enum (`Error`,
`ConflictKind`, `CompoundKind`) is, per the
[Cargo SemVer reference](https://doc.rust-lang.org/cargo/reference/semver.html#enum-non-exhaustive),
a breaking change that would normally require a major bump (0.2.0).
This release ships as **0.1.5** intentionally:

1. Pre-1.0 Cargo convention permits breaking changes on any bump,
   including patches.
2. All known downstream consumers of `ktav::Error` (the six language
   bindings under `ktav-lang/`) call `Err(e) => e.to_string()` only.
   No exhaustive `match err { Error::Io(_) => …, Error::Syntax(_)
   => …, Error::Message(_) => … }` patterns exist in the ecosystem
   that this change would silently break.
3. The seven canonical-category Display strings remain byte-identical
   to 0.1.4, so any hypothetical out-of-tree consumer doing string
   matching keeps working unmodified.

If your code does keep an exhaustive match over `ktav::Error` and
this release breaks it, add an `_ => …` arm. That arm is now
required forever and will not need to change again as future
variants are added.

## [0.1.4] — 2026-04-26

### Changed

- **`Frame::Object` initial capacity 4 → 8** (`src/parser/frame.rs`).
  The parser's per-compound `IndexMap` now pre-sizes for 8 entries
  instead of 4, which eliminates the first growth/rehash for the
  typical 5–8-field config row. This is the **untyped** parse path
  (`ktav::parse → Value`) — the same path every C-ABI binding
  (PHP/JS/Python/Go/Java/C#) walks through `cabi`, so they all see
  the speedup once they pick up 0.1.4.
- Net impact on the `parse_to_value` bench (3-run median): small
  **−30%** (18.9 µs → 13.3 µs), large **−13%** (5.04 ms → 4.4 ms),
  medium in the noise (~−3%).

One-line change; full test suite (334 cases incl. spec conformance)
unaffected.

## [0.1.3] — 2026-04-26

Same content as the yanked 0.1.2 — re-released through the new
automated `Release` workflow (CI verify → `cargo publish`) so future
releases never depend on a manual `cargo publish` from a maintainer's
machine. 0.1.2 was yanked solely to validate the pipeline end-to-end
on a fresh version (crates.io is immutable; we can't re-publish 0.1.2
itself).

## [0.1.2] — 2026-04-26

Re-publish of 0.1.1's contents with the source tree run through
`cargo fmt`. 0.1.1 was yanked because the new files (`benches/vs_json.rs`,
`src/thin/event*.rs`, `src/thin/fast_num.rs`) hadn't been formatted
through rustfmt before publish, which tripped the CI lint check on the
tag push. **Functionally identical to 0.1.1** — only whitespace differs.

## [0.1.1] — 2026-04-26

### Changed

- **Typed-deserialization fast path** — `from_str` and `from_file` no
  longer build a `ThinValue` tree as an intermediate. The parser now
  emits a flat `Vec<Event>` directly into a bump arena, and the serde
  deserializer walks it linearly with a single cursor — one allocation
  per document instead of one per compound, and no per-node enum-
  discriminant load behind a `Box`-style indirection. Net impact on a
  275 KB config: **−18.7%** on `parse → struct` (3.60 ms → 2.93 ms).
- **`fast_num` byte-loop atoi** — the `i8`..`i64` / `u8`..`u64` paths
  in the typed deserializer skip the generic `<T as FromStr>` route
  and call hand-rolled `parse_i64` / `parse_u64` with a width check.
  Floats stay on `f64::from_str`.

### Added

- `Event` token enum and `EventCursor` walker (`thin/event*.rs`),
  internal — not exposed in the public surface.

### Removed

- `ThinValue` enum and its `ThinDeserializer` (replaced by the event
  stream — both were `pub(crate)`, so no breakage at the public API).

### Behavior change

- **Interleaved dotted-key prefixes are now rejected as a conflict**.
  A document like `a.x: 1\nb.y: 2\na.z: 3` (synthetic `a` opened, then
  closed by `b.`, then re-opened by `a.z`) used to silently merge into
  one `a` object via the tree-builder. The event-stream tokenizer
  cannot do that without buffering the whole document, so it now
  surfaces a clear conflict error suggesting the user group lines with
  the same prefix together. Documents with grouped dotted keys (the
  canonical pattern) are unaffected — every spec-conformance fixture
  still passes.

## [0.1.0] — 2026-04-22

Initial release. Implements [Ktav spec 0.1.0](https://github.com/ktav-lang/spec/blob/main/versions/0.1/spec.md).

### Added

- **Parser** — turns Ktav text into a `Value` (owned) or a `ThinValue`
  (zero-copy view over the input buffer). Line-based state machine
  with dotted-key expansion, multi-line strings (stripped and
  verbatim), JSON-style keywords `null` / `true` / `false`, and
  typed-scalar markers `:i` (Integer) and `:f` (Float).
- **Serializer** — two paths:
  - `ktav::to_string` (direct text emission, primary path).
  - `ktav::ser::to_value` / `ktav::render` (two-step for users who
    want to inspect a `Value` between stages).
  Both emit `::` automatically for strings that would otherwise be
  mis-read by the parser, and emit `:i` / `:f` for Rust numeric
  types.
- **Deserializer** — zero-copy path via `ThinValue<'a>` and
  `ThinDeserializer`. Object keys and single-line scalar values are
  borrowed directly from the input; only multi-line strings allocate.
  Accepts both typed-marker and plain-string forms of numbers, so
  documents written without markers deserialize transparently via
  `FromStr`.
- **Serde integration** — `from_str`, `from_file`, `to_string`,
  `to_file` accept any `T: Serialize` / `DeserializeOwned`, including
  `#[derive]`-generated types, nested structs, `Vec`, `Option`,
  `HashMap`, and the usual externally-tagged enum forms. Rust integer
  types (`u8`..`u128`, `i8`..`i128`, `usize`, `isize`) serialize with
  `:i`; floats (`f32`, `f64`) with `:f`; `NaN` and `±Infinity` are
  rejected by the serializer (not representable in Ktav 0.1.0).
- **Raw marker `::`** — forces a value to be a literal String, both
  in pair position (`key:: value`) and as an array-item prefix
  (`:: value`).
- **Typed markers `:i` and `:f`** — explicit Integer / Float in pair
  position (`port:i 8080`, `ratio:f 0.5`) and as array-item prefixes
  (`:i 42`, `:f 3.14`). Values stored as strings at the `Value` layer
  to preserve arbitrary precision.
- **Multi-line strings** — `( ... )` (common-indent stripped) and
  `(( ... ))` (verbatim). Round-trips byte-for-byte via the verbatim
  form.
- **Public `Value` enum** — `Null`, `Bool`, `Integer`, `Float`,
  `String`, `Array`, `Object` (backed by `IndexMap` with
  `rustc_hash::FxBuildHasher`). `Value::as_integer` / `as_float`
  accessors; analogous on `ThinValue`.
- **Error reporting** — every syntax error carries a line number;
  deserialization errors carry a dotted path (`upstreams.[0].port`).
  Typed-scalar violations surface as `InvalidTypedScalar` in the
  message prefix.
- **Spec conformance tests** — `tests/spec_conformance.rs` runs the
  language-agnostic suite from the `ktav-lang/spec` repository
  (resolved via `KTAV_SPEC_DIR` env or `../spec` fallback). Three
  checks: Value-equals-JSON-oracle, invalid-fixtures-rejected, and
  lossless Value-level round-trip through the renderer.

### Performance (criterion, 22 KB typed config, Windows release)

- `parse → struct`: **275 µs** (~80 MB/s)
- `render struct → text`: **46 µs** (~475 MB/s)
- `round-trip`: **377 µs**

### Dependencies

- `serde` with `derive`
- `indexmap` with the `serde` feature
- `rustc-hash` (FxHash — fast and deterministic; not
  collision-resistant, which a config parser does not need)

### MSRV

`rustc 1.70` or newer.
