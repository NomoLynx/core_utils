//! Copy project resources beside Cargo's compiled executable from a build script.
//!
//! Provides the two entry points of the `copy_to_output` crate using only `std`,
//! plus [`copy_to_folder`] and [`copy_batch`] for explicit destination folders.
//! Errors use [`io::Result`] rather than `anyhow::Result`.
//! Relative source paths are resolved against `CARGO_MANIFEST_DIR` (or the current
//! directory when outside Cargo). Files and directories retain their base name;
//! directories are copied recursively and existing files are overwritten.
//! Symbolic links in the source tree are rejected to avoid cycles.
//!
//! In this package's build script, include this module directly: a build script
//! cannot import its own package's library. For example:
//!
//! ```ignore
//! #[path = "src/copy_to_output.rs"]
//! mod copy_to_output;
//!
//! fn main() -> std::io::Result<()> {
//! println!("cargo:rerun-if-changed=src/ansi.md");
//! let profile = std::env::var("PROFILE").expect("Cargo sets PROFILE");
//! copy_to_output::copy_to_output("src/ansi.md", &profile)
//! }
//! ```
//!
//! This would copy the resource to `target/debug/ansi.md` in a normal debug
//! build, not the private build-script `OUT_DIR`. Emit `rerun-if-changed` for
//! each resource in the calling build script to track resource edits.

use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Copy a file to the default output folder, preserving its path relative to `src`.
///
/// Accepts an absolute path or a path relative to `CARGO_MANIFEST_DIR` (the
/// current directory outside Cargo). For example, `src/ansi.md` is copied to
/// `target/debug/ansi.md`, and `src/docs/guide.md` to
/// `target/debug/docs/guide.md` in a normal debug build. The project's `src`
/// folder and source file are canonicalized before computing the relative path.
///
/// Cargo's `OUT_DIR` determines the output folder when available. Otherwise,
/// uses `CARGO_TARGET_DIR/PROFILE`, defaulting to `target/debug` under the
/// project folder when those variables are absent. Like [`copy_to_output`],
/// this fallback does not discover Cargo configuration files or workspace roots.
///
/// Creates missing destination folders and overwrites existing files. Rejects
/// directories, source symbolic links, and files outside the project's `src` folder.
/// The existing copy safety checks apply. The calling build script should emit
/// `cargo:rerun-if-changed` for the source file.
///
/// ```no_run
/// # fn main() -> std::io::Result<()> {
/// core_utils::copy_to_output::copy_to_output_relative("src/ansi.md")?;
/// # Ok(())
/// # }
/// ```
pub fn copy_to_output_relative<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let manifest_dir = project_directory()?;
    let out_dir = env::var_os("OUT_DIR").map(PathBuf::from);
    let target_dir = env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_owned());
    let output = output_directory(
        &manifest_dir,
        out_dir.as_deref(),
        target_dir.as_deref(),
        &profile,
    )?;
    copy_relative_into(&manifest_dir, path.as_ref(), &output)
}

fn copy_relative_into(project: &Path, path: &Path, output: &Path) -> io::Result<()> {
    let project = fs::canonicalize(project)?;
    let source = project.join(path);
    if !fs::symlink_metadata(&source)?.file_type().is_file() {
        return Err(invalid_input(
            "source must be a regular file, not a symbolic link",
        ));
    }
    let source = fs::canonicalize(source)?;
    let source_root = fs::canonicalize(project.join("src"))?;
    let relative = source
        .strip_prefix(&source_root)
        .map_err(|_| invalid_input("source file must be inside the project's src folder"))?;
    let parent = relative
        .parent()
        .ok_or_else(|| invalid_input("source must have a src-relative file path"))?;
    copy_into(&source, &output.join(parent))
}

/// Copy a file or directory into the Cargo output directory.
///
/// `build_type` is a profile directory such as `"debug"` or `"release"`.
/// During a Cargo build, `OUT_DIR` determines the actual profile directory and
/// takes precedence over this argument (including for custom profiles).
/// Without `OUT_DIR`, the destination is `CARGO_TARGET_DIR/build_type`, or
/// `CARGO_MANIFEST_DIR/target/build_type` if no target directory is configured.
/// The fallback does not discover Cargo configuration files or workspace roots.
///
/// Missing sources, invalid output paths, symbolic links, and filesystem errors
/// are returned to the caller. A directory copy can be partially completed on
/// failure; existing destination files not present in the source are retained.
pub fn copy_to_output(path: &str, build_type: &str) -> io::Result<()> {
    copy_to_output_path(Path::new(path), build_type)
}

/// Like [`copy_to_output`], but also accepts non-UTF-8 paths.
pub fn copy_to_output_path(path: &Path, build_type: &str) -> io::Result<()> {
    let manifest_dir = project_directory()?;
    let out_dir = env::var_os("OUT_DIR").map(PathBuf::from);
    let target_dir = env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    let output = output_directory(
        &manifest_dir,
        out_dir.as_deref(),
        target_dir.as_deref(),
        build_type,
    )?;
    copy_into(&manifest_dir.join(path), &output)
}

/// Copy a source file or directory into an explicitly chosen folder.
///
/// The destination is `target_folder/source.file_name()`. Missing folders are
/// created and existing files are overwritten. Directory sources are copied
/// recursively. The safety checks and error behavior of [`copy_to_output`] apply.
///
/// Both arguments accept strings, [`Path`], or [`PathBuf`]. Relative paths are
/// resolved against `CARGO_MANIFEST_DIR`, or the current directory outside Cargo.
/// Absolute paths are used unchanged. Unlike [`copy_to_output`], this function
/// does not append a profile or infer the destination from `OUT_DIR`.
pub fn copy_to_folder<S, D>(source: S, target_folder: D) -> io::Result<()>
where
    S: AsRef<Path>,
    D: AsRef<Path>,
{
    let base = project_directory()?;
    copy_into(
        &base.join(source.as_ref()),
        &base.join(target_folder.as_ref()),
    )
}

/// Copy a batch of `(source, target_folder)` pairs using [`copy_to_folder`].
///
/// Accepts arrays, vectors, iterators, and owned or borrowed `HashMap`s. For a
/// borrowed list, use `.iter().map(|(source, folder)| (source, folder))`, or
/// `.iter().copied()` when its path values are references.
///
/// Pairs are processed in iteration order; the first error stops the batch.
/// Earlier copies are not rolled back. If multiple sources map to the same
/// destination filename, the last copy wins. `HashMap` iteration order is
/// unspecified, so avoid conflicting destinations when using a map.
/// An empty batch succeeds without copying anything. This function does not
/// emit Cargo directives; the calling build script should emit
/// `cargo:rerun-if-changed` for each source.
///
/// ```no_run
/// use core_utils::copy_to_output::copy_batch;
/// use std::collections::HashMap;
///
/// # fn main() -> std::io::Result<()> {
/// let files = vec![
/// ("src/ansi.md", "target/debug/docs"),
/// ("Cargo.toml", "target/debug/metadata"),
/// ];
/// copy_batch(files.iter().copied())?; // Retain the list.
/// copy_batch(files)?; // Or consume it.
///
/// let mut files = HashMap::new();
/// files.insert("src/ansi.md", "target/debug/docs");
/// copy_batch(&files)?; // Retain the map.
/// copy_batch(files)?; // Or consume it.
/// # Ok(())
/// # }
/// ```
pub fn copy_batch<I, S, D>(copies: I) -> io::Result<()>
where
    I: IntoIterator<Item = (S, D)>,
    S: AsRef<Path>,
    D: AsRef<Path>,
{
    for (source, target_folder) in copies {
        copy_to_folder(source, target_folder)?;
    }
    Ok(())
}

fn project_directory() -> io::Result<PathBuf> {
    env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .map_or_else(env::current_dir, Ok)
}

fn invalid_input(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn output_directory(
    manifest_dir: &Path,
    out_dir: Option<&Path>,
    target_dir: Option<&Path>,
    build_type: &str,
) -> io::Result<PathBuf> {
    if let Some(out_dir) = out_dir {
        // Cargo uses <target>/<optional triple>/<profile>/build/<package>/out.
        if out_dir.file_name() != Some(std::ffi::OsStr::new("out")) {
            return Err(invalid_input(
                "OUT_DIR does not have Cargo's build directory layout",
            ));
        }
        let profile_dir = out_dir.ancestors().find_map(|ancestor| {
            (ancestor.file_name() == Some(std::ffi::OsStr::new("build")))
                .then(|| ancestor.parent())
                .flatten()
        });
        return profile_dir
            .map(Path::to_path_buf)
            .ok_or_else(|| invalid_input("OUT_DIR does not have Cargo's build directory layout"));
    }

    let mut components = Path::new(build_type).components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err(invalid_input(
            "build_type must be a single profile directory name",
        ));
    }
    let target = manifest_dir.join(target_dir.unwrap_or_else(|| Path::new("target")));
    Ok(target.join(build_type))
}

fn copy_into(source: &Path, output: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        return Err(invalid_input("source symbolic links are not supported"));
    }
    let name = source
        .file_name()
        .ok_or_else(|| invalid_input("source must have a file or directory name"))?;
    let canonical_source = fs::canonicalize(source)?;
    fs::create_dir_all(output)?;
    let output = fs::canonicalize(output)?;
    let destination = output.join(name);
    if destination == canonical_source
        || (metadata.is_dir() && output.starts_with(&canonical_source))
    {
        return Err(invalid_input(
            "destination must not be the source or inside the source directory",
        ));
    }
    copy_entry(source, &destination)
}

fn copy_entry(source: &Path, destination: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    // Do not follow destination links when overwriting existing resources either.
    match fs::symlink_metadata(destination) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(invalid_input(
                "destination symbolic links are not supported",
            ));
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    if metadata.is_dir() {
        fs::create_dir_all(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_entry(&entry.path(), &destination.join(entry.file_name()))?;
        }
        Ok(())
    } else if metadata.is_file() {
        fs::copy(source, destination).map(|_| ())
    } else {
        Err(invalid_input(
            "only regular files and directories can be copied",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
            loop {
                let path = env::temp_dir().join(format!(
                    "color-copy-to-output-{}-{}",
                    std::process::id(),
                    NEXT_ID.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("cannot create test directory: {error}"),
                }
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolves_cargo_output_layouts() {
        let root = TempDir::new();
        for profile in [
            "target/debug",
            "custom/release",
            "custom/aarch64-unknown-linux-gnu/production",
        ] {
            let expected = root.0.join(profile);
            let out_dir = expected.join("build/package-123/hash-456/out");
            assert_eq!(
                output_directory(&root.0, Some(&out_dir), None, "ignored").unwrap(),
                expected
            );
        }
    }

    #[test]
    fn resolves_fallback_output_directories() {
        let root = TempDir::new();
        assert_eq!(
            output_directory(&root.0, None, None, "debug").unwrap(),
            root.0.join("target/debug")
        );
        assert_eq!(
            output_directory(&root.0, None, Some(Path::new("artifacts")), "release").unwrap(),
            root.0.join("artifacts/release")
        );
        let absolute_target = root.0.join("absolute-target");
        assert_eq!(
            output_directory(&root.0, None, Some(&absolute_target), "debug").unwrap(),
            absolute_target.join("debug")
        );
    }

    #[test]
    fn rejects_invalid_output_paths() {
        for profile in ["", ".", "..", "../debug", "nested/debug"] {
            assert!(output_directory(Path::new("project"), None, None, profile).is_err());
        }
        assert!(output_directory(
            Path::new("project"),
            Some(Path::new("unexpected/out")),
            None,
            "debug"
        )
        .is_err());
    }

    #[test]
    fn copies_and_overwrites_file() {
        let root = TempDir::new();
        let source = root.0.join("resource.txt");
        let output = root.0.join("target/debug");
        fs::write(&source, "first").unwrap();
        copy_to_folder(&source, &output).unwrap();
        assert_eq!(fs::read(output.join("resource.txt")).unwrap(), b"first");
        fs::write(&source, "new").unwrap();
        copy_to_folder(&source, &output).unwrap();
        assert_eq!(fs::read(output.join("resource.txt")).unwrap(), b"new");
        assert_eq!(fs::read(&source).unwrap(), b"new");
    }

    #[test]
    fn copies_directories_recursively() {
        let root = TempDir::new();
        let source = root.0.join("assets");
        let output = root.0.join("output");
        fs::create_dir_all(source.join("nested/empty")).unwrap();
        fs::write(source.join("nested/data.bin"), [0, 1, 255]).unwrap();
        copy_to_folder(&source, &output).unwrap();
        assert_eq!(
            fs::read(output.join("assets/nested/data.bin")).unwrap(),
            [0, 1, 255]
        );
        assert!(output.join("assets/nested/empty").is_dir());
    }

    #[test]
    fn copies_batch_from_owned_and_borrowed_lists() {
        let root = TempDir::new();
        let first = root.0.join("first.txt");
        let second = root.0.join("second.txt");
        fs::write(&first, "first").unwrap();
        fs::write(&second, "second").unwrap();
        let files = vec![
            (first, root.0.join("output/docs")),
            (second, root.0.join("output/config")),
        ];

        copy_batch(files.iter().map(|(source, folder)| (source, folder))).unwrap();
        assert_eq!(fs::read(files[0].1.join("first.txt")).unwrap(), b"first");
        assert_eq!(fs::read(files[1].1.join("second.txt")).unwrap(), b"second");
        fs::write(&files[0].0, "updated").unwrap();
        copy_batch(files).unwrap();
        assert_eq!(
            fs::read(root.0.join("output/docs/first.txt")).unwrap(),
            b"updated"
        );
    }

    #[test]
    fn copies_batch_from_owned_and_borrowed_hashmaps() {
        let root = TempDir::new();
        let source = root.0.join("source.txt");
        let assets = root.0.join("assets");
        let output = root.0.join("output");
        fs::write(&source, "text").unwrap();
        fs::create_dir(&assets).unwrap();
        fs::write(assets.join("data.bin"), [0, 255]).unwrap();
        let files = std::collections::HashMap::from([
            (source.clone(), output.clone()),
            (assets, output.clone()),
        ]);

        copy_batch(&files).unwrap();
        assert_eq!(fs::read(output.join("source.txt")).unwrap(), b"text");
        assert_eq!(fs::read(output.join("assets/data.bin")).unwrap(), [0, 255]);
        fs::write(&source, "updated").unwrap();
        copy_batch(files).unwrap();
        assert_eq!(fs::read(output.join("source.txt")).unwrap(), b"updated");
    }

    #[test]
    fn empty_batch_succeeds() {
        copy_batch(Vec::<(&str, &str)>::new()).unwrap();
    }

    #[test]
    fn batch_stops_at_first_error_without_rollback() {
        let root = TempDir::new();
        let first = root.0.join("first.txt");
        let last = root.0.join("last.txt");
        let output = root.0.join("output");
        fs::write(&first, "first").unwrap();
        fs::write(&last, "last").unwrap();
        let error = copy_batch([
            (first, &output),
            (root.0.join("missing"), &output),
            (last, &output),
        ])
        .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(fs::read(output.join("first.txt")).unwrap(), b"first");
        assert!(!output.join("last.txt").exists());
    }

    #[test]
    fn batch_overwrites_in_iteration_order() {
        let root = TempDir::new();
        let first = root.0.join("first");
        let second = root.0.join("second");
        let output = root.0.join("output");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        fs::write(first.join("same.txt"), "first").unwrap();
        fs::write(second.join("same.txt"), "second").unwrap();

        copy_batch([
            (first.join("same.txt"), &output),
            (second.join("same.txt"), &output),
        ])
        .unwrap();
        assert_eq!(fs::read(output.join("same.txt")).unwrap(), b"second");
    }

    #[test]
    fn reports_missing_source() {
        let root = TempDir::new();
        let error = copy_into(&root.0.join("missing"), &root.0.join("output")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn rejects_copying_onto_itself_or_into_source() {
        let root = TempDir::new();
        let source = root.0.join("assets");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("data.txt"), "unchanged").unwrap();
        assert!(copy_into(&source.join("data.txt"), &source).is_err());
        assert!(copy_into(&source, &root.0).is_err());
        assert!(copy_into(&source, &source.join("nested")).is_err());
        assert_eq!(fs::read(source.join("data.txt")).unwrap(), b"unchanged");
    }
}
