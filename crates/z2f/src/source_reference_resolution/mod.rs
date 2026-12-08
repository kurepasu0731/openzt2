use std::path::{Path, PathBuf};

use crate::{
    archive_overlay::winning_archive_entry_for_path,
    paths::normalize_asset_path_for_case_insensitive_archive_lookup, ArchiveSet,
};

const UI_REFERENCE_EXTENSIONS: [&str; 15] = [
    "bmp", "cur", "dds", "jpg", "jpeg", "png", "tga", "nif", "bfb", "wav", "mp3", "ogg", "xml",
    "zt2", "old",
];

impl ArchiveSet {
    /// Resolves an authored source reference without inflating any archive
    /// entry. Exact virtual paths, paths relative to the referring document,
    /// and unique source basenames are accepted.
    #[must_use]
    pub fn resolve_source_reference(&self, from: &Path, reference: &str) -> Option<PathBuf> {
        const SOURCE_EXTENSIONS: [&str; 16] = [
            "xml", "dl", "maxml", "zt2", "tsk", "beh", "trk", "old", "bfm", "dat", "dds", "jpg",
            "jpeg", "png", "bmp", "tga",
        ];

        self.resolve_reference(from, reference, &SOURCE_EXTENSIONS)
    }

    /// Resolves one D3D9 Effects include as an independent overlay entry.
    #[must_use]
    pub fn resolve_effect_include(&self, from: &Path, reference: &str) -> Option<PathBuf> {
        self.resolve_reference(from, reference, &["fx", "fxh", "h"])
    }

    /// Resolves a Lua source or bytecode reference without inflating it.
    #[must_use]
    pub fn resolve_script_reference(&self, from: &Path, reference: &str) -> Option<PathBuf> {
        const EXTENSIONS: [&str; 3] = ["lua", "bin", "luac"];
        let path = normalize_asset_path_for_case_insensitive_archive_lookup(
            Path::new(reference.trim()),
        );
        let stem = path.extension().map(|_| path.with_extension(""));
        let resolve = |reference: &str, allow_basename_fallback| {
            self.resolve_reference_with_optional_basename_fallback(
                from, reference, &EXTENSIONS, allow_basename_fallback,
            )
        };
        // Classic data may name a Lua source whose local compiled equivalent
        // is a .bin file. Prefer that concrete path over another scenario's
        // globally unique .lua basename.
        resolve(reference, false)
            .or_else(|| stem.as_ref().and_then(|path| path.to_str()).and_then(|stem| resolve(stem, false)))
            .or_else(|| resolve(reference, true))
            .or_else(|| stem.as_ref().and_then(|path| path.to_str()).and_then(|stem| resolve(stem, true)))
    }

    /// Resolves an authored audio-clip reference without inflating it.
    #[must_use]
    pub fn resolve_audio_reference(&self, from: &Path, reference: &str) -> Option<PathBuf> {
        self.resolve_reference(from, reference, &["wav", "mp3", "ogg"])
    }

    /// Resolves an authored native model reference without inflating it.
    #[must_use]
    pub fn resolve_model_reference(&self, from: &Path, reference: &str) -> Option<PathBuf> {
        self.resolve_model_reference_with_blue_fang_bfb_preference(from, reference, false)
    }

    /// Resolves an authored native model reference, honoring the Blue Fang
    /// renderer selector even when XML names a legacy NIF. Retains the
    /// authored NIF when no BFB with that stem is available.
    #[must_use]
    pub fn resolve_model_reference_with_blue_fang_bfb_preference(
        &self,
        from: &Path,
        reference: &str,
        prefer_blue_fang_bfb: bool,
    ) -> Option<PathBuf> {
        // Mods may also name glTF models directly.
        const NETIMMERSE_FIRST_EXTENSIONS: [&str; 4] = ["nif", "bfb", "glb", "gltf"];
        const BLUE_FANG_BFB_FIRST_EXTENSIONS: [&str; 4] = ["bfb", "nif", "glb", "gltf"];
        let authored_path = normalize_asset_path_for_case_insensitive_archive_lookup(
            Path::new(reference.trim()),
        );
        // An explicitly authored glTF model is not a legacy NIF. The
        // renderer preference must not replace it with a same-stem BFB.
        let preferred_bfb = (prefer_blue_fang_bfb
            && authored_path.extension().is_none_or(|extension| extension.eq_ignore_ascii_case("nif")))
            .then(|| authored_path.with_extension("bfb"));
        if let Some(winner) = preferred_bfb.as_ref().and_then(|path| path.to_str()).and_then(|reference| {
            self.resolve_reference_with_optional_basename_fallback(
                from, reference, &BLUE_FANG_BFB_FIRST_EXTENSIONS, false,
            )
        }) {
            return Some(winner);
        }
        let extensions = if prefer_blue_fang_bfb {
            &BLUE_FANG_BFB_FIRST_EXTENSIONS
        } else {
            &NETIMMERSE_FIRST_EXTENSIONS
        };
        let stem = authored_path.extension().map(|_| authored_path.with_extension(""));
        let resolve = |reference: &str, allow_basename_fallback| {
            self.resolve_reference_with_optional_basename_fallback(
                from, reference, extensions, allow_basename_fallback,
            )
        };
        resolve(reference, false)
            .or_else(|| stem.as_ref().and_then(|path| path.to_str()).and_then(|stem| resolve(stem, false)))
            // Renderer preference is meaningful only within the same asset
            // path before falling back to globally unique filenames.
            .or_else(|| preferred_bfb.as_ref().and_then(|path| path.to_str()).and_then(|bfb| resolve(bfb, true)))
            .or_else(|| resolve(reference, true))
            .or_else(|| stem.as_ref().and_then(|path| path.to_str()).and_then(|stem| resolve(stem, true)))
    }

    /// Resolves model and material textures in their local directory tree
    /// before falling back to globally unique basenames. Materials commonly
    /// live beneath `Materials`, beside normal- and low-detail images.
    #[must_use]
    pub fn resolve_model_texture_reference(&self, from: &Path, reference: &str) -> Option<PathBuf> {
        const IMAGE_EXTENSIONS: [&str; 6] = ["dds", "tga", "jpg", "bmp", "png", "jpeg"];
        let normalized_reference =
            normalize_asset_path_for_case_insensitive_archive_lookup(Path::new(reference.trim()));
        let name = normalized_reference.file_name()?;
        if normalized_reference.extension().is_some_and(|extension| {
            !IMAGE_EXTENSIONS
                .iter()
                .any(|candidate| extension.eq_ignore_ascii_case(candidate))
        }) {
            return None;
        }
        let parent = normalize_asset_path_for_case_insensitive_archive_lookup(from)
            .parent()?
            .to_owned();
        let state = self
            .overlay_state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let local_directories = parent
            .ancestors()
            .flat_map(|ancestor| [ancestor.join(name), ancestor.join("shared").join(name)]);
        for candidate in [
            normalized_reference.clone(),
            parent.join(&normalized_reference),
        ]
        .into_iter()
        .chain(local_directories)
        {
            let candidates = std::iter::once(candidate.clone()).chain(
                IMAGE_EXTENSIONS
                    .iter()
                    .filter(|_| normalized_reference.extension().is_none())
                    .map(|extension| candidate.with_extension(extension)),
            );
            for candidate in candidates {
                // A root basename must not take the global alias shortcut
                // while more specific model directories remain to be tried.
                if let Some(winner) = state.winning_entries_by_normalized_path.get(&candidate) {
                    return Some(winner.original_archive_path.clone());
                }
            }
        }
        drop(state);
        self.resolve_reference(from, reference, &IMAGE_EXTENSIONS)
    }

    /// Resolves one UI-authored media or source reference against the current
    /// priority overlay. UI lowering asks for concrete references only; it
    /// never needs a cloned view of the complete archive overlay.
    pub fn resolve_ui_reference(&self, from: &Path, reference: &str) -> Option<PathBuf> {
        self.resolve_reference(from, reference, &UI_REFERENCE_EXTENSIONS)
    }

    /// Resolves UI paths without substituting an asset from another directory.
    /// Callers can check exact loose files before accepting a basename fallback.
    #[must_use]
    pub fn resolve_ui_reference_without_basename_fallback(
        &self,
        from: &Path,
        reference: &str,
    ) -> Option<PathBuf> {
        self.resolve_reference_with_optional_basename_fallback(
            from,
            reference,
            &UI_REFERENCE_EXTENSIONS,
            false,
        )
    }

    fn resolve_reference(
        &self,
        from: &Path,
        reference: &str,
        extensions: &[&str],
    ) -> Option<PathBuf> {
        self.resolve_reference_with_optional_basename_fallback(from, reference, extensions, true)
    }

    fn resolve_reference_with_optional_basename_fallback(
        &self,
        from: &Path,
        reference: &str,
        extensions: &[&str],
        allow_basename_fallback: bool,
    ) -> Option<PathBuf> {
        let reference =
            normalize_asset_path_for_case_insensitive_archive_lookup(Path::new(reference.trim()));
        if reference.as_os_str().is_empty() {
            return None;
        }
        if reference.extension().is_some_and(|extension| {
            !extensions
                .iter()
                .any(|candidate| extension.eq_ignore_ascii_case(candidate))
        }) {
            return None;
        }
        let state = self
            .overlay_state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let parent = normalize_asset_path_for_case_insensitive_archive_lookup(from)
            .parent()
            .map(Path::to_owned)
            .unwrap_or_default();
        // Complete concrete-path resolution before accepting an unrelated
        // unique basename. In particular, a global NIF must not shadow a
        // local BFB when an authored reference has no extension.
        let exact = |candidate: &Path| {
            state.winning_entries_by_normalized_path.get(candidate)
                .map(|winner| winner.original_archive_path.clone())
        };
        let direct = [reference.clone(), parent.join(&reference)]
            .into_iter()
            .find_map(|candidate| exact(&candidate));
        if direct.is_some() {
            return direct;
        }
        if reference.extension().is_none() {
            for extension in extensions {
                for candidate in [
                    parent.join(&reference).with_extension(extension),
                    reference.with_extension(extension),
                ] {
                    if let Some(winner) = exact(&candidate) {
                        return Some(winner);
                    }
                }
            }
        }
        if allow_basename_fallback {
            let name = reference.file_name()?;
            let name = Path::new(name);
            let fallback = |candidate: &Path| {
                winning_archive_entry_for_path(&state, candidate)
                    .map(|winner| winner.original_archive_path.clone())
            };
            if let Some(winner) = fallback(name) {
                return Some(winner);
            }
            if reference.extension().is_none() {
                for extension in extensions {
                    if let Some(winner) = fallback(&name.with_extension(extension)) {
                        return Some(winner);
                    }
                }
            }
        }
        None
    }
}
