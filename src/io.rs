use std::borrow::Cow;
use std::fs;
use std::io::Read;
use std::path::Path;

#[cfg(feature = "gzip")]
use flate2::read::MultiGzDecoder;

use crate::errors::{NzbFromBytesError, NzbFromFileError};

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];
const MAX_INPUT_SIZE: usize = 512 * 1024 * 1024;

#[cfg(feature = "gzip")]
fn ungzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>, NzbFromBytesError> {
    // Read at most `limit + 1` bytes so we can detect overflow without decompressing the rest.
    let mut decoder = MultiGzDecoder::new(bytes).take((limit as u64).saturating_add(1));
    // `+ 1` leaves room for `read_to_end`'s final EOF check without reallocating.
    let mut decompressed = Vec::with_capacity(bytes.len().min(limit).saturating_add(1));
    decoder
        .read_to_end(&mut decompressed)
        .map_err(NzbFromBytesError::Gzip)?;
    if decompressed.len() > limit {
        return Err(NzbFromBytesError::SizeLimit { limit });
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
                return Err(NzbFromFileError::SizeLimit {
                    path: path.to_path_buf(),
                    limit,
                });
            }
            // `+ 1` leaves room for `read_to_end`'s final EOF check without doubling the buffer.
            (meta.len() as usize).saturating_add(1)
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
        return Err(NzbFromFileError::SizeLimit {
            path: path.to_path_buf(),
            limit,
        });
    }
    Ok(bytes)
}

fn decode_bytes_with_limit(bytes: &[u8], limit: usize) -> Result<Cow<'_, str>, NzbFromBytesError> {
    if bytes.len() > limit {
        return Err(NzbFromBytesError::SizeLimit { limit });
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
    use super::*;

    #[test]
    fn test_decode_bytes_size_limit() {
        let xml = fs::read("tests/nzbs/spec_example.nzb").unwrap();

        let exact = decode_bytes_with_limit(&xml, xml.len()).unwrap();
        assert_eq!(exact.as_bytes(), xml.as_slice());

        let too_small = xml.len() - 1;
        let err = decode_bytes_with_limit(&xml, too_small).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::SizeLimit { limit } if limit == too_small));
    }

    #[test]
    fn test_read_with_limit() {
        let path = Path::new("tests/nzbs/spec_example.nzb");
        let xml = fs::read(path).unwrap();

        let exact = read_with_limit(path, xml.len()).unwrap();
        assert_eq!(exact, xml);

        let too_small = xml.len() - 1;
        let err = read_with_limit(path, too_small).unwrap_err();
        assert_eq!(err.path(), path);
        assert!(matches!(
            err,
            NzbFromFileError::SizeLimit { path: p, limit } if p == path && limit == too_small
        ));
    }

    #[cfg(feature = "gzip")]
    #[test]
    fn test_ungzip_size_limit() {
        use std::io::Write;
        let xml = fs::read("tests/nzbs/spec_example.nzb").unwrap();
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&xml).unwrap();
        let compressed = encoder.finish().unwrap();

        let exact = ungzip(&compressed, xml.len()).unwrap();
        assert_eq!(exact, xml);

        let too_small = xml.len() - 1;
        let err = ungzip(&compressed, too_small).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::SizeLimit { limit } if limit == too_small));
    }
}
