//! The texts of `codecs` of CPython 3.13.

/// The path of `codecs.py`, which CPython 3.13 freezes, so its frame has no
/// code.
pub(crate) const CODECS: &str = "<frozen codecs>";

/// The function `decode` of `sys.py` of the prelude, which a traceback
/// shows as `BufferedIncrementalDecoder.decode` of `codecs.py`, with its
/// name and the line of the frame.
pub(crate) const DECODE: (&str, usize) = ("decode", 325);
