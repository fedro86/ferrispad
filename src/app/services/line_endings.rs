//! Line-ending normalization shared with `build.rs` (T0133), which includes
//! this file with `#[path]`: a Windows checkout (`core.autocrlf`) turns
//! THIRD-PARTY-NOTICES.md into CRLF, and the embedded notices must be the
//! same text on every platform.

/// `bytes` with every CRLF turned into LF. A lone CR stays as it is.
pub fn to_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_lf;

    #[test]
    fn notices_crlf_becomes_lf() {
        assert_eq!(to_lf(b"a\r\nb\r\n\r\nc"), b"a\nb\n\nc");
        assert_eq!(to_lf(b"a\nb\n"), b"a\nb\n");
        assert_eq!(to_lf(b"lone\rcr\r"), b"lone\rcr\r");
        assert_eq!(to_lf("é\r\n→".as_bytes()), "é\n→".as_bytes());
        assert_eq!(to_lf(b""), b"");
    }
}
