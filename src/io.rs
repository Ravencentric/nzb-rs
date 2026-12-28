use std::borrow::Cow;
use std::fs;
use std::io::Read;
use std::path::Path;

#[cfg(feature = "gzip")]
use flate2::read::MultiGzDecoder;

use crate::errors::{NzbFromBytesError, NzbFromFileError};

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];
pub(crate) const MAX_INPUT_SIZE: usize = 512 * 1024 * 1024;

#[cfg(feature = "gzip")]
fn ungzip_capacity_hint(bytes: &[u8], limit: usize) -> usize {
    const MIN_GZIP_LEN: usize = 18;
    const MAX_PREALLOC_RATIO: usize = 64;
    const MAX_PREALLOC_BYTES: usize = 32 * 1024 * 1024;

    if bytes.len() < MIN_GZIP_LEN {
        return bytes.len().min(limit).saturating_add(1);
    }

    // A gzip trailer ends with a 4-byte little-endian uncompressed size (mod 2^32).
    // Bound the hint so a spoofed trailer on untrusted input cannot trigger a huge upfront allocation.
    let isize_hint = bytes
        .last_chunk::<4>()
        .map_or(0, |tail| u32::from_le_bytes(*tail) as usize);

    let ratio_cap = bytes.len().saturating_mul(MAX_PREALLOC_RATIO);
    let size_cap = MAX_PREALLOC_BYTES.max(bytes.len());
    let cap = ratio_cap.min(size_cap).min(limit);

    // `+ 1` leaves room for `read_to_end`'s final EOF check without reallocating.
    isize_hint.max(bytes.len()).min(cap).saturating_add(1)
}

#[cfg(feature = "gzip")]
fn ungzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>, NzbFromBytesError> {
    // Read at most `limit + 1` bytes so we can detect overflow without decompressing the rest.
    let mut decoder = MultiGzDecoder::new(bytes).take((limit as u64).saturating_add(1));
    let mut decompressed = Vec::with_capacity(ungzip_capacity_hint(bytes, limit));
    decoder
        .read_to_end(&mut decompressed)
        .map_err(NzbFromBytesError::Gzip)?;
    if decompressed.len() > limit {
        return Err(NzbFromBytesError::SizeLimitExceeded { limit });
    }
    Ok(decompressed)
}

fn read_with_limit(path: &Path, limit: usize) -> Result<Vec<u8>, NzbFromFileError> {
    let file = fs::File::open(path).map_err(|source| NzbFromFileError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let cap = match file.metadata() {
        Ok(meta) if meta.is_file() => {
            if meta.len() > limit as u64 {
                return Err(NzbFromFileError::SizeLimitExceeded {
                    path: path.to_path_buf(),
                    limit,
                });
            }
            // `+ 1` leaves room for `read_to_end`'s final EOF check without doubling the buffer.
            usize::try_from(meta.len()).unwrap_or(limit).saturating_add(1)
        }
        _ => 0,
    };
    // Still cap the read with `.take(limit + 1)` for pipes or files that grow while reading.
    let mut bytes = Vec::with_capacity(cap);
    file.take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|source| NzbFromFileError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() > limit {
        return Err(NzbFromFileError::SizeLimitExceeded {
            path: path.to_path_buf(),
            limit,
        });
    }
    Ok(bytes)
}

fn decode_bytes_with_limit(bytes: &[u8], limit: usize) -> Result<Cow<'_, str>, NzbFromBytesError> {
    if bytes.len() > limit {
        return Err(NzbFromBytesError::SizeLimitExceeded { limit });
    }
    if bytes.starts_with(&GZIP_MAGIC) {
        #[cfg(feature = "gzip")]
        {
            let decompressed = ungzip(bytes, limit)?;
            let xml = String::from_utf8(decompressed).map_err(|err| err.utf8_error())?;
            return Ok(Cow::Owned(xml));
        }
        #[cfg(not(feature = "gzip"))]
        {
            return Err(NzbFromBytesError::GzipUnsupported);
        }
    }

    let xml = std::str::from_utf8(bytes)?;
    Ok(Cow::Borrowed(xml))
}

/// Reads a file from disk, capping the read at 512 MiB.
pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>, NzbFromFileError> {
    read_with_limit(path, MAX_INPUT_SIZE)
}

/// Decodes raw UTF-8 or gzip-compressed bytes into XML text, capping input at 512 MiB.
pub(crate) fn decode_bytes(bytes: &[u8]) -> Result<Cow<'_, str>, NzbFromBytesError> {
    decode_bytes_with_limit(bytes, MAX_INPUT_SIZE)
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "gzip")]
    use rstest::rstest;

    use super::*;
    use crate::testing::Fixture;
    #[cfg(feature = "gzip")]
    use crate::testing::gzip;

    #[test]
    fn test_decode_bytes_size_limit() {
        let xml = Fixture::new("spec_example.nzb").bytes();

        let exact = decode_bytes_with_limit(&xml, xml.len()).unwrap();
        assert_eq!(exact.as_bytes(), xml.as_slice());

        let too_small = xml.len() - 1;
        let err = decode_bytes_with_limit(&xml, too_small).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::SizeLimitExceeded { limit } if limit == too_small));
    }

    #[test]
    fn test_read_with_limit() {
        let fixture = Fixture::new("spec_example.nzb");
        let path = fixture.path();
        let xml = fixture.bytes();

        let exact = read_with_limit(path, xml.len()).unwrap();
        assert_eq!(exact, xml);

        let too_small = xml.len() - 1;
        let err = read_with_limit(path, too_small).unwrap_err();
        assert_eq!(err.path(), path);
        assert!(matches!(
            err,
            NzbFromFileError::SizeLimitExceeded { path: p, limit } if p == path && limit == too_small
        ));
    }

    #[cfg(feature = "gzip")]
    #[test]
    fn test_ungzip_size_limit() {
        let xml = Fixture::new("spec_example.nzb").bytes();
        let compressed = gzip(&xml);

        let exact = ungzip(&compressed, xml.len()).unwrap();
        assert_eq!(exact, xml);

        let too_small = xml.len() - 1;
        let err = ungzip(&compressed, too_small).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::SizeLimitExceeded { limit } if limit == too_small));
    }

    #[cfg(feature = "gzip")]
    #[test]
    fn test_ungzip_multi_member() {
        let xml = Fixture::new("spec_example.nzb").bytes();
        let mid = xml.len() / 2;
        let multi_member = [gzip(&xml[..mid]), gzip(&xml[mid..])].concat();

        let decoded = ungzip(&multi_member, MAX_INPUT_SIZE).unwrap();
        assert_eq!(decoded, xml);
    }

    #[cfg(feature = "gzip")]
    struct CapacityHintCase {
        len: usize,
        trailer_isize: Option<u32>,
        limit: usize,
        expected: usize,
    }

    #[cfg(feature = "gzip")]
    #[rstest]
    #[case::normal_trailer(CapacityHintCase {
        len: 100,
        trailer_isize: Some(2_000),
        limit: MAX_INPUT_SIZE,
        expected: 2_001,
    })]
    #[case::small_trailer_uses_input_len(CapacityHintCase {
        len: 100,
        trailer_isize: Some(10),
        limit: MAX_INPUT_SIZE,
        expected: 101,
    })]
    #[case::truncated_ignores_trailer(CapacityHintCase {
        len: 10,
        trailer_isize: None,
        limit: MAX_INPUT_SIZE,
        expected: 11,
    })]
    #[case::spoofed_small_input_capped_by_ratio(CapacityHintCase {
        len: 20,
        trailer_isize: Some(u32::MAX),
        limit: MAX_INPUT_SIZE,
        expected: 20 * 64 + 1,
    })]
    #[case::spoofed_medium_input_capped_by_max_prealloc(CapacityHintCase {
        len: 1024 * 1024,
        trailer_isize: Some(u32::MAX),
        limit: MAX_INPUT_SIZE,
        expected: 32 * 1024 * 1024 + 1,
    })]
    #[case::respects_small_limit(CapacityHintCase {
        len: 100,
        trailer_isize: Some(2_000),
        limit: 500,
        expected: 501,
    })]
    fn test_ungzip_capacity_hint(#[case] case: CapacityHintCase) {
        let mut bytes = vec![0u8; case.len];
        if let Some(isize_val) = case.trailer_isize {
            bytes[case.len - 4..].copy_from_slice(&isize_val.to_le_bytes());
        }
        assert_eq!(ungzip_capacity_hint(&bytes, case.limit), case.expected);
    }
}
