//! The texts of `codecs` of CPython 3.13.

use super::frames::{LibraryFrame, PreludeFunction};

/// The function of `sys.py` of the prelude that a traceback shows as
/// `BufferedIncrementalDecoder.decode` of `codecs.py`. CPython 3.13 freezes
/// the module, so its frame has no code.
pub(crate) const FRAMES: [PreludeFunction; 1] = [PreludeFunction {
    own: "decode",
    frame: LibraryFrame {
        path: "<frozen codecs>",
        name: "decode",
        line: 325,
        code: "",
    },
    call: None,
}];
