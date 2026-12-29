use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Normalizes a source path to `/` separators and removes a leading `./`.
pub fn normalize_source_path(source: &str) -> String {
    let normalized = source.trim().replace('\\', "/");
    let mut collapsed = String::with_capacity(normalized.len());
    let mut previous_was_slash = false;
    for ch in normalized.chars() {
        if ch == '/' {
            if previous_was_slash {
                continue;
            }
            previous_was_slash = true;
        } else {
            previous_was_slash = false;
        }
        collapsed.push(ch);
    }
    let normalized = collapsed;
    normalized
        .strip_prefix("./")
        .unwrap_or(&normalized)
        .to_string()
}

/// Creates a file's parent directory, if it has a non-empty parent.
pub fn ensure_parent_dir<P: AsRef<Path>>(file_path: P) -> io::Result<()> {
    let file_path = file_path.as_ref();
    if let Some(parent) = file_path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

/// Converts a file path to a file URI format.
pub fn to_file_uri(path: &str) -> String {
    let p = std::path::Path::new(path)
        .canonicalize()
        .unwrap_or_else(|_| std::path::PathBuf::from(path));

    let p = p.to_string_lossy().replace("\\", "/");

    format!("file:///{}", p)
}

/// Extracts the file extension from a given file path, returning it as an Option<&str>.
pub fn get_file_extension(file_path: &str) -> Option<&str> {
    if let Some(extension) = Path::new(file_path).extension() {
        extension.to_str()
    } else {
        None
    }
}

/// Extracts the file name without its extension from a given file path, returning it as an Option<String>.
pub fn get_file_name_without_extension(file_path: &str) -> Option<String> {
    std::path::Path::new(file_path)
        .file_stem()
        .and_then(|name| name.to_str())
        .map(|x| x.to_string())
}

/// Replaces the file extension of the given file path with a new extension,
/// returning the new file path as an Option<String>.
pub fn replace_file_extension(file_path: &str, new_extension: &str) -> PathBuf {
    let path = PathBuf::from(file_path);
    replace_extension(path, new_extension)
}

/// Replaces the extension of the given PathBuf with the specified extension.
/// Returns the new PathBuf with the updated extension.
pub fn replace_extension(path: PathBuf, extension: &str) -> PathBuf {
    let mut new_path = path;
    new_path.set_extension(extension);
    new_path
}

/// Recursively get total size of a folder in bytes
pub fn folder_size<P: AsRef<Path>>(path: P) -> u64 {
    let mut total: u64 = 0;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Ok(metadata) = fs::metadata(&path) {
                    total += metadata.len();
                }
            } else if path.is_dir() {
                total += folder_size(path);
            }
        }
    }
    total
}

// Example:
// let size = folder_size_excluding("C:/MyCode/Rust/visualize", &[".git", "target"])?;
// println!("Size (bytes): {}", size);
pub fn folder_size_excluding<P: AsRef<Path>>(root: P, excluded_names: &[&str]) -> io::Result<u64> {
    let excluded: HashSet<&str> = excluded_names.iter().copied().collect();
    walk(root.as_ref(), &excluded)
}

fn walk(path: &Path, excluded: &HashSet<&str>) -> io::Result<u64> {
    let mut total = 0u64;

    for entry_result in std::fs::read_dir(path)? {
        let entry = entry_result?;
        let file_type = entry.file_type()?;
        let name = entry.file_name();

        if file_type.is_dir() {
            if should_exclude(&name, excluded) {
                continue;
            }
            total += walk(&entry.path(), excluded)?;
        } else if file_type.is_file() {
            total += entry.metadata()?.len();
        } else if file_type.is_symlink() {
            continue;
        }
    }

    Ok(total)
}

fn should_exclude(name: &OsStr, excluded: &HashSet<&str>) -> bool {
    name.to_str().map(|s| excluded.contains(s)).unwrap_or(false)
}

pub fn get_file_containing_folder(file_path: &str) -> Option<String> {
    std::path::Path::new(file_path)
        .parent()
        .and_then(|parent| parent.to_str())
        .map(|s| {
            if s.is_empty() {
                ".".to_string()
            } else {
                s.to_string()
            }
        })
}

pub fn get_files_in_folder(folder_path: &str, extension_str: &str) -> Vec<String> {
    if !std::path::Path::new(folder_path).exists() {
        return Vec::default();
    }

    let mut file_paths = Vec::new();
    let Ok(entries) = fs::read_dir(folder_path) else {
        return Vec::default();
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let extension_option = path.extension();
        if let Some(extension) = extension_option {
            let current_ext = extension.to_string_lossy();
            if path.is_file()
                && (current_ext == extension_str || &format!(".{current_ext}") == extension_str)
            {
                if let Some(path_string) = path.to_str() {
                    file_paths.push(path_string.to_owned());
                }
            }
        }
    }

    file_paths
}

pub fn file_exists<S>(file_path: S) -> bool
where
    S: AsRef<str>,
{
    if let Ok(metadata) = fs::metadata(file_path.as_ref()) {
        metadata.is_file()
    } else {
        false
    }
}

pub fn path_file_exists(folder: &str, file: &str) -> bool {
    let path_buff = PathBuf::new();
    let file_path = path_buff.join(folder).join(file);
    if let Some(path_str) = file_path.to_str() {
        file_exists(path_str)
    } else {
        false
    }
}

pub fn folder_exists(path: &str) -> bool {
    if let Ok(metadata) = fs::metadata(path) {
        metadata.is_dir()
    } else {
        false
    }
}

pub fn read_file_to_string<S>(path: S) -> String
where
    S: AsRef<str>,
{
    if std::fs::metadata(path.as_ref()).is_ok() {
        let path2 = Path::new(path.as_ref());

        if let Ok(s) = read_file_content(path2) {
            s
        } else {
            panic!("file at {:?} has error", path2)
        }
    } else {
        panic!("file at {} cannot be found", path.as_ref())
    }
}

pub fn read_file_content<P: AsRef<Path>>(file_path: P) -> std::io::Result<String> {
    read_text_file(file_path)
}

/// Reads a UTF-8 text file using a consistent fallible interface.
pub fn read_text_file<P: AsRef<Path>>(file_path: P) -> std::io::Result<String> {
    fs::read_to_string(file_path)
}

pub fn read_lines_except_comment(filename: &str) -> Vec<String> {
    std::fs::read_to_string(filename)
        .unwrap()
        .lines()
        .map(String::from)
        .filter(|x| !x.starts_with("//"))
        .collect()
}

/// Determines whether the output file needs to be regenerated based on the modification times of the input and output files.
/// Returns `true` if the output file does not exist or if the input file has been modified more recently than the output file.
pub fn needs_generation(input: &Path, output: &Path) -> bool {
    needs_generation_result(input, output).unwrap_or(true)
}

/// Fallible form of [`needs_generation`]. Missing output or input metadata
/// errors are reported explicitly instead of being silently converted to panic.
pub fn needs_generation_result(input: &Path, output: &Path) -> io::Result<bool> {
    if !output.exists() {
        return Ok(true);
    }

    let input_time = fs::metadata(input)?.modified()?;
    let output_time = fs::metadata(output)?.modified()?;
    Ok(input_time > output_time)
}

pub fn write_to_file_from_pathbuff(path: &PathBuf, content: &str) -> std::io::Result<()> {
    write_to_file(&path.to_string_lossy(), content)
}

pub fn write_binary_to_file(file_path: &str, content: &[u8]) -> std::io::Result<()> {
    let path = Path::new(file_path);
    ensure_parent_dir(path)?;
    let mut file = File::create(path)?;
    file.write_all(content)?;
    Ok(())
}

/// Writes the given content to the specified file.
/// Creates the parent directories if they do not exist.
/// Returns a `std::io::Result<()>` indicating success or failure.
pub fn write_to_file(file_name: &str, content: &str) -> std::io::Result<()> {
    let file_path = Path::new(file_name);
    ensure_parent_dir(file_path)?;
    let mut file = File::create(file_path)?;
    file.write_all(content.as_bytes())?;
    Ok(())
}

/// Writes the given content to the specified file if the file name option is `Some`.
/// Does nothing if the file name option is `None`.
/// Returns a `std::io::Result<()>` indicating success or failure.
pub fn write_to_file_option(
    file_name_option: Option<&String>,
    content: &str,
) -> std::io::Result<()> {
    if let Some(file_name) = file_name_option {
        write_to_file(file_name, content)?;
    }
    Ok(())
}

pub fn append_to_file_from_path(path: &Path, content: &str) -> std::io::Result<()> {
    append_to_file(&path.to_string_lossy(), content)
}

pub fn append_to_file_from_pathbuff(path: &PathBuf, content: &str) -> std::io::Result<()> {
    append_to_file(&path.to_string_lossy(), content)
}

pub fn append_to_file(file_name: &str, content: &str) -> std::io::Result<()> {
    let file_path = Path::new(file_name);
    ensure_parent_dir(file_path)?;
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(file_path)?;
    file.write_all(content.as_bytes())?;
    Ok(())
}

pub fn append_to_file_option(
    file_name_option: Option<&String>,
    content: &str,
) -> std::io::Result<()> {
    if let Some(file_name) = file_name_option {
        append_to_file(file_name, content)?;
    }
    Ok(())
}

pub fn delete_file_path(path: &Path) -> std::io::Result<()> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn delete_file_option(file_name_option: Option<&String>) -> std::io::Result<()> {
    if let Some(file_name) = file_name_option {
        if Path::new(file_name).exists() {
            fs::remove_file(file_name)?;
        }
    }
    Ok(())
}

/// Returns the relative path of `file` with respect to `folder` if possible.
/// Returns `None` if `file` is not under `folder`.
pub fn relative_to(folder: &Path, file: &Path) -> Option<PathBuf> {
    file.strip_prefix(folder).ok().map(Path::to_path_buf)
}

pub fn relative_to_str(folder: &str, file: &str) -> Option<String> {
    let folder_path = Path::new(folder);
    let file_path = Path::new(file);
    relative_to(folder_path, file_path).map(|p| p.to_string_lossy().into_owned())
}

pub fn relative_to_str_option(folder: Option<&str>, file: &str) -> Option<String> {
    if let Some(folder) = folder {
        relative_to_str(folder, file)
    } else {
        None
    }
}

use std::str::FromStr;

use crate::string::enum_from_normalized_lookup;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileExtension {
    Txt,
    Md,
    Mermaid,
    Json,
    Xml,
    Csv,
    Yaml,
    Toml,
    Ini,
    Html,
    Css,
    Js,
    Ts,
    Rs,
    Py,
    Java,
    C,
    Cpp,
    H,
    Hpp,
    Go,
    Php,
    Sh,
    Bat,
    Ps1,
    Sql,
    Proto,
    Log,
    Pdf,
    Zip,
    Tar,
    Gz,
    SevenZ,
    Rar,
    Png,
    Jpg,
    Gif,
    Webp,
    Svg,
    Mp3,
    Wav,
    Mp4,
    Mov,
    Avi,
}

impl FileExtension {
    /// Parses a file extension from a string.
    ///
    /// Accepts values with or without a leading dot and ignores case.
    /// Examples: "rs", ".RS", "jpeg", "yml".
    pub fn from_str_value(input: &str) -> Option<Self> {
        enum_from_normalized_lookup(input.trim_start_matches('.'), |key| match key {
            "txt" => Some(Self::Txt),
            "md" | "markdown" | "mdown" | "mkd" | "mkdn" | "mdwn" | "mdtxt" | "rmd" | "qmd"
            | "mdx" => Some(Self::Md),
            "mmd" | "mermaid" => Some(Self::Mermaid),
            "json" => Some(Self::Json),
            "xml" => Some(Self::Xml),
            "csv" => Some(Self::Csv),
            "yaml" | "yml" => Some(Self::Yaml),
            "toml" => Some(Self::Toml),
            "ini" => Some(Self::Ini),
            "html" | "htm" => Some(Self::Html),
            "css" => Some(Self::Css),
            "js" | "mjs" | "cjs" => Some(Self::Js),
            "ts" | "mts" | "cts" => Some(Self::Ts),
            "rs" => Some(Self::Rs),
            "py" => Some(Self::Py),
            "java" => Some(Self::Java),
            "c" => Some(Self::C),
            "cpp" | "cc" | "cxx" => Some(Self::Cpp),
            "h" => Some(Self::H),
            "hpp" | "hh" | "hxx" => Some(Self::Hpp),
            "go" => Some(Self::Go),
            "php" => Some(Self::Php),
            "sh" | "bash" => Some(Self::Sh),
            "bat" | "cmd" => Some(Self::Bat),
            "ps1" => Some(Self::Ps1),
            "sql" => Some(Self::Sql),
            "proto" => Some(Self::Proto),
            "log" => Some(Self::Log),
            "pdf" => Some(Self::Pdf),
            "zip" => Some(Self::Zip),
            "tar" => Some(Self::Tar),
            "gz" | "gzip" => Some(Self::Gz),
            "7z" => Some(Self::SevenZ),
            "rar" => Some(Self::Rar),
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpg),
            "gif" => Some(Self::Gif),
            "webp" => Some(Self::Webp),
            "svg" => Some(Self::Svg),
            "mp3" => Some(Self::Mp3),
            "wav" => Some(Self::Wav),
            "mp4" => Some(Self::Mp4),
            "mov" => Some(Self::Mov),
            "avi" => Some(Self::Avi),
            _ => None,
        })
    }
}

impl FromStr for FileExtension {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_str_value(s).ok_or(())
    }
}

pub fn bytes_to_megabytes(bytes: u64) -> f64 {
    (bytes as f64) / (1024.0 * 1024.0)
}

pub fn bytes_to_kilobytes(bytes: u64) -> f64 {
    (bytes as f64) / 1024.0
}

pub fn bytes_to_gigabytes(bytes: u64) -> f64 {
    (bytes as f64) / (1024.0 * 1024.0 * 1024.0)
}

pub fn bytes_to_terabytes(bytes: u64) -> f64 {
    (bytes as f64) / (1024.0 * 1024.0 * 1024.0 * 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_freshness_checks_missing_paths() {
        let root = std::env::temp_dir().join(format!(
            "core_utils_generation_{}",
            std::process::id()
        ));
        let input = root.join("input.txt");
        let output = root.join("output.txt");
        fs::create_dir_all(&root).unwrap();
        fs::write(&input, "source").unwrap();

        assert_eq!(needs_generation_result(&input, &output).unwrap(), true);
        fs::write(&output, "generated").unwrap();
        assert!(needs_generation_result(&input, &output).is_ok());

        let missing_input = root.join("missing.txt");
        assert!(needs_generation_result(&missing_input, &output).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn reads_text_file() {
        let path = std::env::temp_dir().join(format!("core_utils_read_text_{}.txt", std::process::id()));
        fs::write(&path, "hello\n").unwrap();
        assert_eq!(read_text_file(&path).unwrap(), "hello\n");
        assert!(read_text_file(path.with_extension("missing")).is_err());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn normalizes_source_paths() {
        assert_eq!(normalize_source_path(".\\src\\main.rs"), "src/main.rs");
        assert_eq!(normalize_source_path("./src/main.rs"), "src/main.rs");
        assert_eq!(normalize_source_path("  src\\\\main.rs  "), "src/main.rs");
    }

    #[test]
    fn ensures_parent_directory() {
        let root = std::env::temp_dir().join(format!(
            "core_utils_ensure_parent_{}",
            std::process::id()
        ));
        let nested = root.join("a").join("b").join("file.txt");
        ensure_parent_dir(&nested).unwrap();
        assert!(nested.parent().unwrap().is_dir());
        let _ = fs::remove_dir_all(&root);
    }
}
