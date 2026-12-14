use std::{borrow::Cow, path::PathBuf};

use rho_data_structures::const_default::ConstDefault;

use crate::{BytePos, RelativeBytePos};

pub enum SourceLocation {
    File(PathBuf),
    Virtual(String),
}

impl SourceLocation {
    pub fn display<'a>(&'a self) -> Cow<'a, str> {
        match self {
            Self::File(path) => Cow::Owned(path.display().to_string()),
            Self::Virtual(name) => Cow::Borrowed(name),
        }
    }
}

pub struct SourceFile {
    pub src: String,
    pub location: SourceLocation,
    /// The [`BytePos`] that corresponds to the first byte of the file.
    pub start: BytePos,
    /// The [`BytePos`] that corresponds to the byte after the last byte of the file.
    pub end: BytePos,
    /// The byte offsets of each newline within the file.
    pub newlines: Vec<RelativeBytePos>,
}

impl SourceFile {
    #[inline]
    pub fn new(start: BytePos, end: BytePos, src: String, location: SourceLocation) -> Self {
        let newlines = memchr::memchr_iter(b'\n', src.as_bytes())
            .map(|idx| RelativeBytePos(idx as u32))
            .collect();
        Self {
            src,
            location,
            start,
            end,
            newlines,
        }
    }

    #[must_use]
    #[inline]
    pub fn to_relative(&self, pos: BytePos) -> RelativeBytePos {
        RelativeBytePos(pos - self.start)
    }

    #[must_use]
    #[inline]
    pub fn from_relative(&self, pos: RelativeBytePos) -> BytePos {
        self.start + pos.0
    }

    #[must_use]
    #[inline]
    /// Returns the row index from a byte offset.
    pub fn row(&self, pos: RelativeBytePos) -> usize {
        self.newlines.partition_point(|&p| p < pos)
    }

    #[must_use]
    #[inline]
    /// Returns the offset of the first character of a row. Panics if `index` is out of range.
    pub fn row_start(&self, index: usize) -> RelativeBytePos {
        if index == 0 {
            RelativeBytePos(0)
        } else {
            self.newlines[index - 1] + 1
        }
    }

    #[must_use]
    #[inline]
    /// Returns the offset after the last character of a row.
    pub fn row_end(&self, index: usize) -> RelativeBytePos {
        self.newlines
            .get(index)
            .copied()
            .unwrap_or(RelativeBytePos(self.src.len() as u32))
    }

    pub fn str_from_to(&self, start: RelativeBytePos, end: RelativeBytePos) -> &str {
        &self.src[start.0 as usize..end.0 as usize]
    }

    pub fn str_from(&self, start: RelativeBytePos) -> &str {
        &self.src[start.0 as usize..]
    }
}

#[derive(Default, ConstDefault)]
#[const_default(new)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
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
    pub fn add_file(&mut self, src: String, location: SourceLocation) -> &SourceFile {
        let start = self.last_end() + 1;
        self.files.push(SourceFile::new(
            start,
            start + src.len() as u32,
            src,
            location,
        ));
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
            .unwrap_or_else(|| panic!("{pos:?} not in any source file"))
    }
}
