//! One row of bytes, written the way the format says: a bit goes into the
//! lowest free place of the open bit byte, and a byte of 0 is opened when
//! there is none.

#[derive(Debug, Default)]
pub(crate) struct Out {
    buf: Vec<u8>,
    at: usize,
    used: u8,
}

impl Out {
    pub(crate) fn new() -> Self {
        Self {
            buf: Vec::new(),
            at: 0,
            used: 8,
        }
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub(crate) fn len(&self) -> usize {
        self.buf.len()
    }

    pub(crate) fn bit(&mut self, v: bool) {
        if self.used == 8 {
            self.at = self.buf.len();
            self.used = 0;
            self.buf.push(0);
        }
        if let Some(byte) = self.buf.get_mut(self.at) {
            *byte |= u8::from(v) << self.used;
        }
        self.used += 1;
    }

    /// A number of `n` bits, lowest first. It may go over into the next bit byte.
    pub(crate) fn bits(&mut self, v: u32, n: u32) {
        for i in 0..n {
            self.bit(v >> i & 1 == 1);
        }
    }

    pub(crate) fn raw(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
    }

    /// Unsigned LEB128, shortest form.
    pub(crate) fn varint(&mut self, mut v: u128) {
        while v > 127 {
            self.buf.push((v & 127) as u8 | 128);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }
}
