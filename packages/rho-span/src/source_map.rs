use crate::BytePos;

pub struct SourceFile {
    pub src: String,
    /// The [`BytePos`] that corresponds to the first byte of the file.
    pub start: BytePos,
    /// The [`BytePos`] that corresponds to the byte after the last byte of the file.
    pub end: BytePos,
    /// The byte offsets of each newline within the file.
    lines: Vec<u32>,
}

impl SourceFile {
    pub fn new(start: BytePos, end: BytePos, src: String) -> Self {
        let lines = memchr::memchr_iter(b'\n', src.as_bytes())
            .map(|idx| idx as u32)
            .collect();
        Self {
            start,
            end,
            src,
            lines,
        }
    }
}

#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub const fn new() -> Self {
        Self { files: vec![] }
    }

    /// Returns a reference to the last file in the source map.
    #[inline]
    pub fn last_file(&self) -> Option<&SourceFile> {
        self.files.last()
    }

    /// Returns the end position of the last file in the source map, or 0 if the source map is
    /// empty.
    #[inline]
    pub fn last_end(&self) -> BytePos {
        self.last_file().map(|f| f.end).unwrap_or_default()
    }

    /// Adds a [`SourceFile`] and returns a reference to it.
    #[inline]
    pub fn add_file(&mut self, src: String) -> &SourceFile {
        let start = self.last_end() + 1;
        self.files
            .push(SourceFile::new(start, start + src.len() as u32, src));
        self.files.last().unwrap()
    }

    /// Returns a reference the [`SourceFile`] containing `pos`, or [`None`] if `pos` is beyond the
    /// end of the last file.
    #[inline]
    pub fn try_get_file(&self, pos: BytePos) -> Option<&SourceFile> {
        let idx = self
            .files
            .partition_point(|f| f.start <= pos)
            .checked_sub(1)?;
        (pos <= self.last_end()).then_some(&self.files[idx])
    }

    /// Returns a reference to the [`SourceFile`] containing `pos`. Panics if `pos` is beyond the
    /// end of the last file.
    #[inline]
    pub fn get_file(&self, pos: BytePos) -> &SourceFile {
        self.try_get_file(pos)
            .unwrap_or_else(|| panic!("BytePos {pos:?} not in any source file"))
    }
}
