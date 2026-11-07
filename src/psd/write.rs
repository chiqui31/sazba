//! Writing a PSD's bytes: a big-endian buffer with length fields filled in afterwards, and
//! PackBits, the run-length coding of its pixel rows.

use crate::{Error, Result};

/// A growing buffer of big-endian values, as every PSD value is stored.
#[derive(Debug, Default)]
pub(super) struct Out(Vec<u8>);

impl Out {
    /// The bytes written.
    pub(super) fn into_inner(self) -> Vec<u8> {
        self.0
    }

    /// The number of bytes written so far.
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }

    pub(super) fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    pub(super) fn u16(&mut self, v: u16) {
        self.bytes(&v.to_be_bytes());
    }

    pub(super) fn i16(&mut self, v: i16) {
        self.bytes(&v.to_be_bytes());
    }

    pub(super) fn u32(&mut self, v: u32) {
        self.bytes(&v.to_be_bytes());
    }

    pub(super) fn i32(&mut self, v: i32) {
        self.bytes(&v.to_be_bytes());
    }

    pub(super) fn f32(&mut self, v: f32) {
        self.bytes(&v.to_be_bytes());
    }

    pub(super) fn f64(&mut self, v: f64) {
        self.bytes(&v.to_be_bytes());
    }

    pub(super) fn zeros(&mut self, n: usize) {
        self.0.resize(self.0.len() + n, 0);
    }

    /// Starts a 32-bit length field, which [`Out::end_len`] fills with the number of bytes written
    /// after it; returns where those bytes start.
    pub(super) fn begin_len(&mut self) -> usize {
        self.u32(0);
        self.0.len()
    }

    /// Fills the length field started at `start` (see [`Out::begin_len`]); fails past 4 GiB, the
    /// most a PSD section can hold.
    pub(super) fn end_len(&mut self, start: usize) -> Result<()> {
        let len = u32::try_from(self.0.len() - start)
            .map_err(|_| Error::Invalid("the file would be over 4 GiB, the PSD limit".into()))?;
        if let Some(field) = self.0.get_mut(start - 4..start) {
            field.copy_from_slice(&len.to_be_bytes());
        }
        Ok(())
    }

    /// Zero bytes up to a multiple of `align` bytes since `start`.
    pub(super) fn pad_from(&mut self, start: usize, align: usize) {
        let over = (self.0.len() - start) % align;
        if over != 0 {
            self.zeros(align - over);
        }
    }
}

/// Appends `row` to `out` in PackBits: runs of 2 to 128 equal bytes as a count byte (1 - n) and
/// the byte, and the bytes between as a count byte (n - 1) and up to 128 bytes. Never writes
/// -128, which readers skip.
pub(super) fn packbits(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let run = row[i..]
            .iter()
            .take(128)
            .take_while(|&&b| b == row[i])
            .count();
        if run >= 2 {
            out.push((1 - run as i16) as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        // Literal bytes, until a run of three begins (a run of two costs as much inside).
        let start = i;
        while i < row.len() && i - start < 128 {
            if row.get(i + 1) == Some(&row[i]) && row.get(i + 2) == Some(&row[i]) {
                break;
            }
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&row[start..i]);
    }
}

/// A `width`-wide 8-bit plane in PSD's RLE: each row's byte count (16 bits), then the rows in
/// PackBits. Fails when a row packs to more than 65535 bytes, which a 30000-pixel row can't.
pub(super) fn rle(plane: &[u8], width: usize) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut counts = Vec::new();
    let mut rows = Vec::new();
    for row in plane.chunks(width.max(1)) {
        let before = rows.len();
        packbits(row, &mut rows);
        let n = u16::try_from(rows.len() - before)
            .map_err(|_| Error::Invalid("a pixel row is too long for a PSD".into()))?;
        counts.extend_from_slice(&n.to_be_bytes());
    }
    Ok((counts, rows))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// PackBits decoding, as readers do.
    fn unpack(mut src: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        while let [head, rest @ ..] = src {
            let n = *head as i8;
            if n >= 0 {
                let n = n as usize + 1;
                out.extend_from_slice(&rest[..n]);
                src = &rest[n..];
            } else {
                assert_ne!(n, -128, "PackBits no-op written");
                out.extend(std::iter::repeat_n(rest[0], (1 - i16::from(n)) as usize));
                src = &rest[1..];
            }
        }
        out
    }

    #[test]
    fn packbits_round_trips() {
        let rows: Vec<Vec<u8>> = vec![
            vec![],
            vec![7],
            vec![1, 1],
            vec![1, 2, 2, 3],
            vec![0; 129],
            vec![0; 300],
            (0..=255).collect(),
            (0..400)
                .map(|i| if i % 7 < 3 { 9 } else { (i % 251) as u8 })
                .collect(),
        ];
        for row in rows {
            let mut packed = Vec::new();
            packbits(&row, &mut packed);
            assert_eq!(unpack(&packed), row);
        }
        // A run is two bytes, whatever its length up to 128.
        let mut packed = Vec::new();
        packbits(&[5; 128], &mut packed);
        assert_eq!(packed, [0x81, 5]);
    }

    #[test]
    fn a_plane_is_row_counts_then_rows() {
        let (counts, rows) = rle(&[5; 6], 3).unwrap();
        assert_eq!((counts, rows), (vec![0, 2, 0, 2], vec![0xFE, 5, 0xFE, 5]));
    }

    #[test]
    fn length_fields_are_filled_in_afterwards() {
        let mut out = Out::default();
        out.u8(9);
        let start = out.begin_len();
        out.bytes(b"abc");
        out.pad_from(start, 4);
        out.end_len(start).unwrap();
        assert_eq!(out.into_inner(), [9, 0, 0, 0, 4, b'a', b'b', b'c', 0]);
    }
}
