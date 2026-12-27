//! A text of a limited length, which the builtins write.

pub struct Buffer<const N: usize> {
    bytes: [u8; N],
    pub len: usize,
}

impl<const N: usize> Buffer<N> {
    pub fn new() -> Self {
        Buffer {
            bytes: [0; N],
            len: 0,
        }
    }

    pub fn push(&mut self, c: u8) {
        if let Some(slot) = self.bytes.get_mut(self.len) {
            *slot = c;
            self.len += 1;
        }
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or_default()
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        self.bytes.get_mut(..self.len).unwrap_or_default()
    }

    /// Writes `v` in decimal, with no zero in front.
    pub fn decimal(&mut self, v: u32) {
        let mut power = 1;
        while power <= v / 10 {
            power *= 10;
        }
        while power > 0 {
            self.push(b'0' + (v / power % 10) as u8);
            power /= 10;
        }
    }
}
