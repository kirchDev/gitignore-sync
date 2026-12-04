use std::fmt;

/// One managed block inside the region, e.g. `# region node@v1` … `# endregion`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Stack name as written in the marker, e.g. `node`.
    pub stack: String,
    /// Version from the marker (`node@v1` → 1), so `check` can spot a stale block.
    pub version: u64,
    /// The marker's digits as written, kept only when they do not fit `u64`:
    /// a block this binary carries over unchanged must keep its marker.
    pub digits: Option<String>,
    /// Body lines, verbatim, markers excluded.
    pub lines: Vec<String>,
}

/// A parsed `.gitignore`.
///
/// The header is **input** — it declares which stacks the repo wants. The
/// sections are **output** — what was last rendered. A difference between the
/// two is not an error, it is the pending change.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    /// Raw header lines of the region, up to the first section marker.
    pub header: Vec<String>,
    pub sections: Vec<Section>,
    /// Everything outside the region. Never rendered from a template.
    pub free_zone: Vec<String>,
    /// Whether the source text carried a managed region at all.
    pub has_region: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    /// 1-based.
    pub line: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (line {})", self.message, self.line)
    }
}

impl std::error::Error for ParseError {}
