//! A text of a limited length, which the builtins write.

/// The first `len` of `bytes`. A byte past the `N`-th is dropped, which
/// leaves no path to a panic.
pub struct Buffer<const N: usize> {
    bytes: [u8; N],
    len: usize,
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

    // A copy at each call would make the module of a program larger.
    #[inline(never)]
    pub fn extend(&mut self, bytes: &[u8]) {
        for &c in bytes {
            self.push(c);
        }
    }

    pub fn zeros(&mut self, count: usize) {
        for _ in 0..count {
            self.push(b'0');
        }
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or_default()
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        self.bytes.get_mut(..self.len).unwrap_or_default()
    }

    /// Drops the zeros at the end.
    pub fn trim_zeros(&mut self) {
        while self.bytes().last() == Some(&b'0') {
            self.len -= 1;
        }
    }

    /// Copies the text to the start of `out` and returns its length.
    pub fn copy_to(&self, out: &mut [u8; N]) -> usize {
        for (slot, &c) in out.iter_mut().zip(self.bytes()) {
            *slot = c;
        }
        self.len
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
