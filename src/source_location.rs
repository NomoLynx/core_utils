use std::fmt::{Display, Formatter};

pub const DEFAULT_FILE_PATH: &str = "<unknown>";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFileLocation {
    file_path: String,
    line: usize,
    column: usize,
}

impl SourceFileLocation {
    pub fn new(file_path: String, line: usize, column: usize) -> Self {
        Self {
            file_path,
            line,
            column,
        }
    }

    pub fn file_path(&self) -> &str {
        &self.file_path
    }

    pub fn line(&self) -> usize {
        self.line
    }

    pub fn column(&self) -> usize {
        self.column
    }

    pub fn is_default(&self) -> bool {
        self.file_path == DEFAULT_FILE_PATH && self.line == 0 && self.column == 0
    }

    pub fn set_line_col(&mut self, (line, column): (usize, usize)) {
        self.line = line;
        self.column = column;
    }

    pub fn diagnostic_location(&self) -> Option<crate::diagnostics::SourceLocation> {
        if self.line == 0
            || matches!(self.file_path.as_str(), "<unknown>" | "<generated>")
        {
            return None;
        }
        Some(crate::diagnostics::SourceLocation {
            file: self.file_path.clone(),
            line: self.line,
            column: self.column,
        })
    }
}

impl Default for SourceFileLocation {
    fn default() -> Self {
        Self::new(DEFAULT_FILE_PATH.to_string(), 0, 0)
    }
}

impl From<(usize, usize)> for SourceFileLocation {
    fn from(value: (usize, usize)) -> Self {
        Self::new(DEFAULT_FILE_PATH.to_string(), value.0, value.1)
    }
}

impl Display for SourceFileLocation {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}:{}", self.file_path, self.line, self.column)
    }
}

impl PartialOrd for SourceFileLocation {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if self.file_path != other.file_path {
            return None;
        }
        if self.line != other.line {
            return Some(self.line.cmp(&other.line));
        }
        Some(self.column.cmp(&other.column))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_orders_locations() {
        let location = SourceFileLocation::new("main.c".to_string(), 12, 4);
        assert_eq!(location.to_string(), "main.c:12:4");
        assert!(location > SourceFileLocation::new("main.c".to_string(), 11, 99));
    }

    #[test]
    fn suppresses_unknown_diagnostics() {
        assert!(SourceFileLocation::default().diagnostic_location().is_none());
    }
}
