use super::*;
use codex_utils_path_uri::PathUri;
use pretty_assertions::assert_eq;
use std::path::PathBuf;

const CONTENTS: &[u8] = b"hello\n";

async fn copy(source: &Path, destination: &Path) -> io::Result<()> {
    DirectFileSystem::LOCAL
        .copy(
            &PathUri::from_host_native_path(source)?,
            &PathUri::from_host_native_path(destination)?,
            CopyOptions { recursive: false },
            /*sandbox*/ None,
        )
        .await
}

fn assert_rejected_and_preserved(result: io::Result<()>, source: &Path) -> io::Result<()> {
    let Err(error) = result else {
        panic!("copying a file onto itself should fail");
    };
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(error.to_string(), "fs/copy cannot copy a file onto itself");
    assert_eq!(std::fs::read(source)?, CONTENTS);
    Ok(())
}

fn source_file(dir: &Path) -> io::Result<PathBuf> {
    let source = dir.join("notes.txt");
    std::fs::write(&source, CONTENTS)?;
    Ok(source)
}

#[tokio::test]
async fn copy_rejects_identical_source_and_destination() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;

    assert_rejected_and_preserved(copy(&source, &source).await, &source)
}

#[tokio::test]
async fn copy_rejects_destination_with_dot_component() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;
    let destination = temp.path().join(".").join("notes.txt");

    assert_rejected_and_preserved(copy(&source, &destination).await, &source)
}

#[tokio::test]
async fn copy_rejects_destination_hard_link_to_source() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;
    let destination = temp.path().join("hard-link.txt");
    std::fs::hard_link(&source, &destination)?;

    assert_rejected_and_preserved(copy(&source, &destination).await, &source)?;
    assert_eq!(std::fs::read(&destination)?, CONTENTS);
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn copy_rejects_destination_symlink_to_source() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;
    let destination = temp.path().join("link.txt");
    std::os::unix::fs::symlink(&source, &destination)?;

    assert_rejected_and_preserved(copy(&source, &destination).await, &source)?;
    assert!(
        std::fs::symlink_metadata(&destination)?
            .file_type()
            .is_symlink()
    );
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn copy_rejects_source_symlink_and_destination_naming_same_file() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;
    let source_link = temp.path().join("source-link.txt");
    std::os::unix::fs::symlink("notes.txt", &source_link)?;

    // A symlink source is copied as a symlink; copying it onto its own target
    // must not replace or truncate the target file.
    let result = copy(&source_link, &source).await;
    assert!(
        result.is_err(),
        "copying a symlink onto its target should fail"
    );
    assert_eq!(std::fs::read(&source)?, CONTENTS);
    Ok(())
}

#[tokio::test]
async fn copy_overwrites_different_existing_destination() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;
    let destination = temp.path().join("other.txt");
    std::fs::write(&destination, b"old")?;

    copy(&source, &destination).await?;

    assert_eq!(std::fs::read(&destination)?, CONTENTS);
    assert_eq!(std::fs::read(&source)?, CONTENTS);
    Ok(())
}

#[tokio::test]
async fn copy_creates_missing_destination() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;
    let destination = temp.path().join("new.txt");

    copy(&source, &destination).await?;

    assert_eq!(std::fs::read(&destination)?, CONTENTS);
    assert_eq!(std::fs::read(&source)?, CONTENTS);
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn copy_overwrites_destination_symlink_to_different_file() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = source_file(temp.path())?;
    let other = temp.path().join("other.txt");
    std::fs::write(&other, b"old")?;
    let destination = temp.path().join("link.txt");
    std::os::unix::fs::symlink(&other, &destination)?;

    copy(&source, &destination).await?;

    assert_eq!(std::fs::read(&other)?, CONTENTS);
    assert_eq!(std::fs::read(&source)?, CONTENTS);
    Ok(())
}

#[tokio::test]
async fn recursive_copy_rejects_hard_linked_file_inside_destination() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source_dir = temp.path().join("source");
    let destination_dir = temp.path().join("destination");
    std::fs::create_dir_all(&source_dir)?;
    std::fs::create_dir_all(&destination_dir)?;
    let source = source_file(&source_dir)?;
    std::fs::hard_link(&source, destination_dir.join("notes.txt"))?;

    let result = DirectFileSystem::LOCAL
        .copy(
            &PathUri::from_host_native_path(&source_dir)?,
            &PathUri::from_host_native_path(&destination_dir)?,
            CopyOptions { recursive: true },
            /*sandbox*/ None,
        )
        .await;

    assert_rejected_and_preserved(result, &source)
}
