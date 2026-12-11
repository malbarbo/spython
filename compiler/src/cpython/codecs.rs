//! The texts of `codecs` of CPython 3.13.

/// The path of `codecs.py`, which CPython 3.13 freezes, so its frame has no
/// code.
pub(crate) const CODECS: &str = "<frozen codecs>";

/// Each function of `sys.py` of the prelude that a traceback shows as a
/// function of `codecs.py`, by its qualified name in the prelude, with the
/// name of the function of `codecs.py`, the line of the frame and the code
/// of the line, which a frozen module does not have. `decode` is
/// `BufferedIncrementalDecoder.decode`.
pub(crate) const FRAMES: [(&str, &str, usize, &str); 1] = [("decode", "decode", 325, "")];
