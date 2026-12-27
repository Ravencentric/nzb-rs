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

```rust
use nzb_rs::{Nzb, NzbParseError};

fn main() -> Result<(), NzbParseError> {
    let xml = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
        <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
            <head>
                <meta type="title">Big Buck Bunny</meta>
                <meta type="category">TV</meta>
                <meta type="imdb">tt1254207</meta>
            </head>
            <file poster="John &lt;nzb@nowhere.example&gt;" date="1706440708" subject="[1/1] - &quot;Big Buck Bunny - S01E01.mkv&quot; yEnc (1/2) 1478616">
                <groups>
                    <group>alt.binaries.boneless</group>
                </groups>
                <segments>
                    <segment bytes="739067" number="1">9cacde4c986547369becbf97003fb2c5-9483514693959@example</segment>
                    <segment bytes="739549" number="2">70a3a038ce324e618e2751e063d6a036-7285710986748@example</segment>
                </segments>
            </file>
        </nzb>
        "#;

    let nzb = Nzb::parse(xml)?;
    assert_eq!(nzb.meta().title(), Some("Big Buck Bunny"));
    assert_eq!(nzb.meta().extra("imdb"), ["tt1254207"]);

    let primary = nzb.files().primary();
    let path = primary.path().unwrap();
    assert_eq!(path.name(), "Big Buck Bunny - S01E01.mkv");
    assert!(primary.segments().gaps().is_empty());
    assert!(nzb.par2().is_empty());
    Ok(())
}
```

Or read directly from disk (plain `.nzb` or gzip-compressed `.nzb.gz`, detected automatically):

```rust,no_run
use nzb_rs::{Nzb, NzbFromFileError};

fn main() -> Result<(), NzbFromFileError> {
    let nzb = Nzb::from_file("release.nzb.gz")?;
    println!(
        "{} ({} bytes)",
        nzb.files().primary().path().map_or("unknown", |p| p.name()),
        nzb.size()
    );
    Ok(())
}
```

## Safety

- `nzb-rs` forbids `unsafe` code and uses [`roxmltree`](https://crates.io/crates/roxmltree) (also written in safe Rust) for XML parsing with DTD entity expansion disabled.
- All inputs (strings, raw bytes, file reads, and gzip decompression) are capped at 512 MiB to guard against excessive memory use and decompression bombs.
- Parsing untrusted input should never panic; any panic is a bug and should be reported.

## Acknowledgements

Some parts of this project's codebase, including parsing-related logic and
associated test cases, are inspired by or derived from
[SABnzbd](https://github.com/sabnzbd/sabnzbd).

Thanks to the SABnzbd project and its contributors for their work. Related
sections of code are annotated with comments pointing back to the original
SABnzbd sources where appropriate.

## License

Licensed under either of

 * Apache License, Version 2.0
   ([LICENSE-APACHE](https://github.com/Ravencentric/nzb-rs/blob/main/LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
 * MIT license
   ([LICENSE-MIT](https://github.com/Ravencentric/nzb-rs/blob/main/LICENSE-MIT) or <https://opensource.org/license/MIT>)

at your option.

## Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
