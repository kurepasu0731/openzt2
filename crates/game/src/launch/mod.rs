/// Inputs which change how the process is assembled before Bevy starts.
pub(crate) struct GameLaunchConfiguration {
    pub(crate) enabled_z2f_archive_paths: std::io::Result<Vec<std::path::PathBuf>>,
}

impl GameLaunchConfiguration {
    /// Reads the executable's enabled content archives.
    ///
    /// # Errors
    ///
    /// Returns an error when the content cannot be read.
    pub(crate) fn read_from_process_arguments() -> std::io::Result<Self> {
        Ok(Self {
            enabled_z2f_archive_paths: find_enabled_z2f_archives(),
        })
    }
}

fn find_enabled_z2f_archives() -> std::io::Result<Vec<std::path::PathBuf>> {
    use std::{env, io};

    let directory = env::var_os("OPENZT2_Z2F_PATH")
        .map(std::path::PathBuf::from)
        .map(Ok)
        .unwrap_or_else(|| {
            env::current_exe().and_then(|executable| {
                executable
                    .parent()
                    .map(std::path::Path::to_owned)
                    .ok_or_else(|| io::Error::other("executable has no parent directory"))
            })
        })?;
    let mut archives = std::fs::read_dir(&directory)
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Cannot read {}: {error}", directory.display()),
            )
        })?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    archives.retain(|path| {
        path.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("z2f"))
    });
    order_and_validate_z2f_archives(&directory, archives)
}

fn order_and_validate_z2f_archives(
    directory: &std::path::Path,
    mut archives: Vec<std::path::PathBuf>,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    use std::io;

    let contains_archive = |required: &str| {
        archives.iter().any(|path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(required))
        })
    };
    // A partial UC installation is not silently treated as the classic edition.
    let has_uc_archive = z2f::REQUIRED_ARCHIVES
        .iter()
        .any(|name| contains_archive(name));
    let has_classic_archive = z2f::CLASSIC_REQUIRED_ARCHIVES
        .iter()
        .any(|name| contains_archive(name));
    let classic_edition = !has_uc_archive && has_classic_archive;
    let required_archives: &[&str] = if classic_edition {
        &z2f::CLASSIC_REQUIRED_ARCHIVES
    } else {
        &z2f::REQUIRED_ARCHIVES
    };
    let missing_archives = required_archives
        .iter()
        .filter(|name| !contains_archive(name))
        .copied()
        .collect::<Vec<_>>();
    if !missing_archives.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "Missing: {}\nSearched: {}",
                missing_archives.join(", "),
                directory.display(),
            ),
        ));
    }
    archives.sort_by_cached_key(|path| {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let numbered_archive = name
            .strip_prefix('x')
            .and_then(|name| name.strip_suffix(".z2f"))
            .is_some_and(|name| {
                name.bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'_')
            });
        // Later archives win: classic base files, official patches, then mods.
        // Preserve the existing UC ordering.
        let priority = if classic_edition && z2f::CLASSIC_REQUIRED_ARCHIVES.contains(&name.as_str())
        {
            0_u8
        } else if numbered_archive {
            1
        } else {
            2
        };
        (priority, name)
    });
    Ok(archives)
}

#[cfg(test)]
mod tests {
    use super::order_and_validate_z2f_archives;
    use std::path::{Path, PathBuf};

    #[test]
    fn classic_base_precedes_patch_and_mod() -> std::io::Result<()> {
        let mut archives: Vec<PathBuf> = z2f::CLASSIC_REQUIRED_ARCHIVES
            .iter()
            .map(|name| PathBuf::from(name.to_ascii_uppercase()))
            .collect();
        archives.push(PathBuf::from("x001_000.z2f"));
        archives.push(PathBuf::from("custom.z2f"));
        let ordered = order_and_validate_z2f_archives(Path::new("game"), archives)?;
        assert_eq!(ordered.len(), z2f::CLASSIC_REQUIRED_ARCHIVES.len() + 2);
        assert_eq!(ordered[ordered.len() - 2], PathBuf::from("x001_000.z2f"));
        assert_eq!(ordered[ordered.len() - 1], PathBuf::from("custom.z2f"));
        Ok(())
    }

    #[test]
    fn incomplete_classic_installation_is_rejected() {
        let result = order_and_validate_z2f_archives(
            Path::new("game"),
            vec![PathBuf::from("entities.z2f")],
        );
        let error = result.expect_err("incomplete classic installation");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert!(error.to_string().contains("world.z2f"));
    }

    #[test]
    fn ultimate_collection_order_is_preserved() -> std::io::Result<()> {
        let mut archives: Vec<PathBuf> = z2f::REQUIRED_ARCHIVES
            .iter()
            .rev()
            .map(|name| PathBuf::from(*name))
            .collect();
        archives.push(PathBuf::from("custom.z2f"));
        let ordered = order_and_validate_z2f_archives(Path::new("game"), archives)?;
        assert_eq!(
            ordered,
            [
                PathBuf::from("x300_000.z2f"),
                PathBuf::from("x301_000.z2f"),
                PathBuf::from("x302_000.z2f"),
                PathBuf::from("custom.z2f"),
            ]
        );
        Ok(())
    }

    #[test]
    fn partial_ultimate_collection_is_not_classic() {
        let mut archives: Vec<PathBuf> = z2f::CLASSIC_REQUIRED_ARCHIVES
            .iter()
            .map(|name| PathBuf::from(*name))
            .collect();
        archives.push(PathBuf::from("x300_000.z2f"));
        let result = order_and_validate_z2f_archives(Path::new("game"), archives);
        let error = result.expect_err("incomplete Ultimate Collection installation");
        assert!(error.to_string().contains("x301_000.z2f"));
    }
}
