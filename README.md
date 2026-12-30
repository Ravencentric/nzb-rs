nzb-rs
========

[![Tests](https://img.shields.io/github/actions/workflow/status/Ravencentric/nzb-rs/tests.yml?label=tests)](https://github.com/Ravencentric/nzb-rs/actions/workflows/tests.yml)
[![Latest Version](https://img.shields.io/crates/v/nzb-rs)](https://crates.io/crates/nzb-rs)
[![Documentation](https://docs.rs/nzb-rs/badge.svg)](https://docs.rs/nzb-rs)
![License](https://img.shields.io/crates/l/nzb-rs)

`nzb-rs` is a [spec](https://sabnzbd.org/wiki/extra/nzb-spec) compliant parser for [NZB](https://en.wikipedia.org/wiki/NZB) files.

## Installation

`nzb-rs` is available on [crates.io](https://crates.io/crates/nzb-rs), so you can simply use [cargo](https://github.com/rust-lang/cargo) to install it.

```console
cargo add nzb-rs
```

Features:

- `gzip` *(enabled by default)*: Enables transparent decompression of gzip-compressed NZB inputs in `Nzb::from_bytes` and `Nzb::from_file`.
- `serde`: Enables serialization and deserialization via [serde](https://crates.io/crates/serde).

## Example

```rust,no_run
use nzb_rs::{Nzb, NzbFromFileError};

fn main() -> Result<(), NzbFromFileError> {
    // Plain `.nzb` and gzip-compressed `.nzb.gz` are detected automatically.
    // Use `Nzb::parse(xml)` or `Nzb::from_bytes(bytes)` for in-memory inputs.
    let nzb = Nzb::from_file("release.nzb.gz")?;

    if let Some(title) = nzb.meta().title() {
        println!("Title: {title}");
    }

    let files = nzb.files();
    println!("Size: {} bytes ({:.1}% PAR2)", nzb.size(), nzb.par2().percentage());
    println!("RAR: {}, Obfuscated: {}", files.is_rar(), files.is_obfuscated());

    if let Some(path) = files.primary().path() {
        println!("Primary file: {}", path.name());
    }

    for file in files {
        println!("{} ({} segments)", file.subject(), file.segments().len());
    }

    Ok(())
}
```

## Safety

`nzb-rs` is intended for parsing untrusted NZB files:

- Forbids `unsafe` code and uses [`roxmltree`](https://crates.io/crates/roxmltree) (also safe Rust) with DTD entity expansion disabled.
- Caps all inputs (strings, bytes, files, and gzip decompression) at 512 MiB to guard against memory exhaustion and decompression bombs.
- Rejects whitespace and control characters in segment `Message-ID`s and newsgroup names (plus `<` and `>` in `Message-ID`s).
- Never panics on malformed input; any panic is a bug and should be reported.

## Acknowledgements

Some parts of this project's codebase, including parsing-related logic and
associated test cases, are inspired by or derived from
[SABnzbd](https://github.com/sabnzbd/sabnzbd), and calendar date helpers in
`Timestamp` are adapted from [jiff](https://github.com/BurntSushi/jiff).

Thanks to both projects and their contributors for their work. Related
sections of code are annotated with comments pointing back to the original
sources where appropriate.

## License

Licensed under the Mozilla Public License, Version 2.0
([LICENSE](https://github.com/Ravencentric/nzb-rs/blob/main/LICENSE) or <https://www.mozilla.org/en-US/MPL/2.0/>).
