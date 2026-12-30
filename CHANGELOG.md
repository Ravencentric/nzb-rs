# Changelog

## [Unreleased]

## [0.8.0](https://github.com/Ravencentric/nzb-rs/compare/v0.7.0...v0.8.0) - 2026-12-30

A small follow-up release that hardens NNTP field validation and cleans up
`Gaps`.

- **Breaking:** Renamed `SegmentError::EmptyMessageId` to
  `SegmentError::InvalidMessageId`.
- **Breaking:** Removed the `Display` implementation from `Gaps` (use `Debug`
  or iterate over `Gaps` to format missing ranges yourself).
- `Segment::new` (and `serde` deserialization) now rejects interior whitespace,
  control characters, and angle brackets (`<`, `>`) in `message_id`, and
  `File::new` drops newsgroup names containing interior whitespace or control
  characters. Leading and trailing whitespace is still trimmed so pretty-printed
  multi-line XML keeps working.
- During XML parsing, `<segment>` and `<group>` entries that violate those rules
  are skipped (failing with `NzbParseError::MissingSegments` or
  `NzbParseError::MissingGroups` if a `<file>` has no valid ones left).

## [0.7.0](https://github.com/Ravencentric/nzb-rs/compare/v0.6.0...v0.7.0) - 2026-12-30

This release is basically a full rewrite of the public API. Most of it came
from wanting the library to be harder to misuse (no more half-baked structs
with empty segments or `.par2`-only NZBs), safer to throw at untrusted input,
and way lighter on dependencies.

### Upgrading from 0.6

If you're coming from `0.6.0`, here's what most call sites look like before and
after:

```rust
// 0.6.0
let nzb = Nzb::parse_file("release.nzb.gz")?;
let title = nzb.meta.title.as_deref();
let primary_name = nzb.file().name();
let par2_pct = nzb.par2_percentage();
let has_par2 = nzb.has_par2();
let is_rar = nzb.is_rar();
let names: Vec<&str> = nzb.filenames();
for file in &nzb.files {
    println!("{} ({} segments)", file.subject, file.segments.len());
}

// 0.7.0
let nzb = Nzb::from_file("release.nzb.gz")?;
let title = nzb.meta().title();
let files = nzb.files();
let primary_name = files.primary().path().map(|p| p.name());
let par2_pct = nzb.par2().percentage();
let has_par2 = !nzb.par2().is_empty();
let is_rar = files.is_rar();
let paths: Vec<_> = nzb.paths().collect();
for file in files {
    println!("{} ({} segments)", file.subject(), file.segments().len());
}
```

### What's new

#### Full paths via `File::path()`

Turns out a lot of NZBs (especially BDMV rips) include folder paths in the
subject, not just a bare filename. `File::name()`, `stem()`, and `extension()`
are replaced by `File::path() -> Option<FilePath<'_>>`, which keeps the full
path intact and lets you grab whichever piece you need:

```rust
// Subject: [1/20] - "BDMV/STREAM/00000.m2ts" yEnc (1/500)
if let Some(path) = file.path() {
    assert_eq!(path.as_str(), "BDMV/STREAM/00000.m2ts");
    assert_eq!(path.parent(), Some("BDMV/STREAM"));
    assert_eq!(path.name(), "00000.m2ts");
    assert_eq!(path.stem(), "00000");
    assert_eq!(path.extension(), Some("m2ts"));
}
```

#### Missing segment detection via `Segments::gaps()`

`File::segments()` now returns a non-empty `Segments<'_>` view with a `gaps()`
helper so you can spot incomplete files without walking segment numbers by hand:

```rust
let gaps = file.segments().gaps();
if !gaps.is_empty() {
    println!("missing {} segments: {gaps}", gaps.total()); // e.g. "missing 4 segments: 1-2, 5-6"
    for range in gaps {
        println!("  {}..={}", range.start, range.last);
    }
}
```

#### Separating content files from `.par2` files

`Nzb::files()` now returns a non-empty `Files<'_>` view over the actual content
(non-`.par2`) files, `Nzb::par2()` gives you a `Par2<'_>` view over repair
files, and `Nzb::entries()` returns `&[File]` when you want everything together
(content first, `.par2` after). Release-level helpers (`primary()`, `is_rar()`,
`is_obfuscated()`, `has_extension()`) now live on `Files`, and `.par2` helpers
(`size()`, `percentage()`, `is_empty()`) live on `Par2`.

#### Non-standard `<meta>` tags and `Meta::builder()`

`Meta` now keeps non-standard `<meta type="...">` entries from `<head>` instead
of silently dropping them, with case-insensitive lookup (and `Meta::is_empty()`
to check if anything is set):

```rust
let meta = Meta::builder()
    .title("Big Buck Bunny")
    .category("Movies")
    .tag("1080p")
    .extra("imdb", "tt1254207")
    .build();

assert_eq!(meta.extra("IMDB"), ["tt1254207"]);
```

#### `Nzb::from_bytes` and optional `gzip`

Added `Nzb::from_bytes` for raw UTF-8 or gzip-compressed in-memory buffers,
renamed `Nzb::parse_file` to `Nzb::from_file`, and put gzip decompression
behind a default `gzip` feature (backed by `flate2` + `zlib-rs`). If you only
parse plain XML, turn off default features and you won't pull in any
compression code.

#### Way fewer dependencies (and our own `Timestamp`)

Dropped `chrono`, `dunce`, `itertools`, `lazy-regex`, and `thiserror`, leaving
`roxmltree` as the only required dependency. NZBs only ever store a
whole-second Unix timestamp, so pulling in all of `chrono` just for that felt
silly. It's replaced by a tiny `Timestamp` type (`1970-01-01T00:00:00Z` through
`9999-12-31T23:59:59Z`) with RFC 3339 `Display`/`FromStr`, `SystemTime`
conversions, and `serde` support.

### Other breaking changes

- Fields on `Nzb`, `File`, `Segment`, and `Meta` are now private behind
  getters, with validated constructors (`Nzb::new`, `File::new`, `Segment::new`,
  `Meta::builder`). Removed `Default` from types that can't be empty (`Nzb`,
  `File`, `Segment`, `MetaBuilder`), and `serde::Deserialize` now validates the
  same invariants too.
- `Segment::new` argument order changed from `(size, number, message_id)` to
  `(number, size, message_id)` and now returns `Result<Segment, SegmentError>`.
- Replaced `Nzb::filenames()` with `paths()` across `Nzb`, `Files`, and `Par2`,
  and switched `paths()`, `posters()`, `groups()`, `Meta::extras()`, and
  `Gaps::iter()` to return named iterators in `nzb_rs::iter` (`PathsIter`,
  `PostersIter`, `GroupsIter`, `ExtrasIter`, `GapsIter`) instead of allocating
  a `Vec`.
- Renamed `ParseNzbError` to `NzbParseError` (dropped `From<roxmltree::Error>`
  so `roxmltree` isn't part of the public API, renamed variants to `InvalidXml`,
  `InvalidFileAttribute`, `MissingGroups`, `MissingSegments`, `MissingFiles`,
  added `InvalidXmlDeclaration`, `InvalidDoctype`, `InvalidRootElement`,
  `SizeLimitExceeded`, and attached zero-based `<file>` indices). Renamed
  `ParseNzbFileError` to `NzbFromFileError` (now with `.path()` on all variants)
  and added `NzbFromBytesError`, `NzbError`, `FileError`, `SegmentError`, and
  `TimestampError` with proper `Error::source()` chains.
- `Files::is_rar()` and `Files::is_obfuscated()` now weight files by byte size
  instead of file count (falling back to file count only if total size is `0`),
  both using a `>= 50%` threshold. Removed `Nzb::has_rar()` (use
  `nzb.files().is_rar()` or `nzb.files().iter().any(File::is_rar)`).
- Switched license from `MIT OR Apache-2.0` to `MPL-2.0`.
- Bumped MSRV from `1.89` to `1.101`.

### Safety, fixes & performance

- Capped all inputs (strings, raw bytes, files, and gzip decompression) at
  512 MiB so malformed files or decompression bombs can't eat all your RAM.
- Tightened XML header parsing: properly handles UTF-8 BOMs and comments,
  validates XML declarations, `DOCTYPE` headers, and the `<nzb>` root
  element, rejects illegal control characters and stray tags, and fixes
  panics on multi-byte UTF-8 inputs.
- Stopped flagging standard Blu-ray (`BDMV`) and DVD (`VIDEO_TS`) filenames
  like `00000.m2ts` and `VTS_01_1.VOB` as obfuscated, and fixed obfuscated
  multi-part archives (like `<hash>.part01.rar`, `.vol01+02.par2`,
  `.7z.001`, and `.tar.gz`) slipping past `is_obfuscated()`.
- Allowed unquoted yEnc subjects that leave off the trailing byte count.
- Deduplicated segments by sequence number (first one wins) and sorted numbered
  files (`[1/10]`, `(1/10)`) ahead of unnumbered ones in `File::cmp`.
- Fixed `Par2::percentage()` returning `NaN` when total size is `0`, made
  `Files::primary()` break size ties on the first file, and prevented integer
  overflows when summing huge segment sizes.
- Much faster parsing and lookups overall: dropped all runtime regexes in
  favor of hand-written parsers, and cached parsed size/path/type info on
  `File` so repeated queries are basically free.

## [0.6.0](https://github.com/Ravencentric/nzb-rs/compare/v0.5.13...v0.6.0) - 2025-08-22

- **Breaking:** Replaced stringly-typed file attribute errors with `FileAttributeKind`.
- **Breaking:** Rejected NZBs that don't contain at least one non-`.par2` file.
- Added basic natural sorting for `Nzb.files` based on leading file numbers.
- Reworked stem and extension extraction to be much less brittle.
- Fixed `has_extension` so it only strips a single leading dot.

## 0.5.x (2025-02-08 to 2025-08-18)

- **0.5.13** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.5.12...v0.5.13)): Handled subjects with nested quotes and empty filenames properly.
- **0.5.12** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.5.11...v0.5.12)): Ignored `.par2` files when picking the primary file in an NZB.
- **0.5.11** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.5.10...v0.5.11)): Made the XML sanitizer regex less greedy.
- **0.5.10** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.5.9...v0.5.10)): Stopped subject filename extraction from accidentally chopping off the release group in some cases.
- **0.5.7** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.5.6...v0.5.7)): Migrated to Rust Edition 2024.
- **0.5.5** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.5.4...v0.5.5)): Added another fallback regex for pulling filenames out of subjects.
- **0.5.3** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.5.2...v0.5.3)): Fixed plain (uncompressed) NZB files mistakenly returning a gzip error.
- **0.5.0** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.4.4...v0.5.0)): **Breaking:** Replaced the single error struct with fine-grained error enums, and added support for reading plain and gzip-compressed NZB files from disk.

*(0.5.1, 0.5.2, 0.5.4, 0.5.6, 0.5.8, and 0.5.9 were doc, metadata, and dependency/toolchain updates.)*

## 0.4.x (2025-01-27 to 2025-02-05)

- **0.4.4** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.4.3...v0.4.4)): Fixed the install command in the README (`pip` -> `cargo`, lol).
- **0.4.3** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.4.2...v0.4.3)): Added `Nzb::par2_files`, `Nzb::has_extension`, and `File::has_extension`.
- **0.4.2** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.4.1...v0.4.2)): Sorted `File.groups` and `File.segments` on parse.
- **0.4.1** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.4.0...v0.4.1)): Sorted `Nzb.files` on parse.
- **0.4.0** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.3.1...v0.4.0)): **Breaking:** Renamed `File.datetime` to `File.posted_at`.

## [0.3.0](https://github.com/Ravencentric/nzb-rs/compare/v0.2.0...v0.3.0) - 2025-01-23

- **Breaking:** Renamed public types to idiomatic Rust casing (`NZB` -> `Nzb`, `InvalidNZBError` -> `InvalidNzbError`). *(0.3.1 fixed README links and deduplicated crate docs.)*

## [0.2.0](https://github.com/Ravencentric/nzb-rs/compare/v0.1.3...v0.2.0) - 2025-01-20

- **Breaking:** Removed `NZB::filestems` and `NZB::extensions`.

## 0.1.x (2025-01-19)

- **0.1.3** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.1.2...v0.1.3)): Made `InvalidNZBError.message` public.
- **0.1.2** ([diff](https://github.com/Ravencentric/nzb-rs/compare/v0.1.1...v0.1.2)): Added optional `serde` serialization and deserialization support.
- **0.1.0** ([tag](https://github.com/Ravencentric/nzb-rs/releases/tag/v0.1.0)): Initial release of `nzb-rs`.

[Unreleased]: https://github.com/Ravencentric/nzb-rs/compare/v0.8.0...HEAD
