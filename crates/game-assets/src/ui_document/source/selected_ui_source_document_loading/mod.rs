//! Primary, supporting, and transitively referenced UI source-document loading.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

use bevy::asset::LoadContext;

use crate::source_document::{
    blue_fang_source_document_parsing::parse_blue_fang_source_document,
    ordered_source_document_types::OrderedSourceDocument, path::AssetPath,
};

use super::{
    resolver::resolution_profile::SelectedUiSourceResolutionProfile,
    ui_template_source_path_discovery::collect_referenced_ui_template_source_paths,
};

pub(super) async fn load_primary_supporting_and_referenced_ui_source_documents(
    primary_source_path: &str,
    primary_source_bytes: &[u8],
    asset_archives: &crate::asset_source::AssetArchives,
    template_declaration_paths: &BTreeMap<String, String>,
    load_context: &mut LoadContext<'_>,
) -> io::Result<Vec<OrderedSourceDocument>> {
    let mut source_documents = vec![parse_blue_fang_source_document(
        AssetPath::new(primary_source_path),
        primary_source_bytes,
    )
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?];
    let mut planned_source_paths = BTreeSet::from([AssetPath::new(primary_source_path).key()]);

    let (_, winning_asset_paths) = asset_archives.resolved_paths();
    let load_authored_biome_panels =
        AssetPath::new(primary_source_path).key() == "ui/layout/shell.xml";
    let load_authored_credits =
        AssetPath::new(primary_source_path).key() == "ui/layout/mainmenu.xml";
    let is_xml = |path: &Path| {
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
    };
    let supporting_source_paths =
        SelectedUiSourceResolutionProfile::for_primary_source_path(primary_source_path)
            .supporting_source_paths()
            .into_iter()
            .chain(winning_asset_paths.iter().filter_map(|path| {
                (load_authored_credits
                    && path
                        .parent()
                        .and_then(Path::to_str)
                        .is_some_and(|parent| parent.eq_ignore_ascii_case("ui/layout/credits"))
                    && is_xml(path.as_path()))
                .then(|| path.to_string_lossy().into_owned())
            }))
            .chain(winning_asset_paths.iter().filter_map(|path| {
                (load_authored_biome_panels
                    && path.parent() == Some(Path::new("biomes"))
                    && is_xml(path.as_path()))
                .then(|| path.to_string_lossy().into_owned())
            }))
            // Every document's `xPack` guards test the installed expansions,
            // which the archives register in `xpInfo`.
            .chain(winning_asset_paths.iter().filter_map(|path| {
                (path
                    .parent()
                    .and_then(Path::to_str)
                    .is_some_and(|parent| parent.eq_ignore_ascii_case("xpinfo"))
                    && is_xml(path.as_path()))
                .then(|| path.to_string_lossy().into_owned())
            }));
    for supporting_source_path in supporting_source_paths {
        // The original release lacks the later animal alert and locked-slot
        // overlays, and defines its pause display inside shell.xml. Keep errors fatal for present documents.
        if is_absent_classic_optional_ui_document(asset_archives, &supporting_source_path) {
            continue;
        }
        load_ui_source_document_once(
            &mut source_documents,
            &mut planned_source_paths,
            &supporting_source_path,
            load_context,
        )
        .await?;
    }

    loop {
        let unplanned_template_source_paths = collect_referenced_ui_template_source_paths(
            &source_documents,
            template_declaration_paths,
        )
        .into_iter()
        .filter(|source_path| !planned_source_paths.contains(&AssetPath::new(source_path).key()))
        .collect::<Vec<_>>();
        if unplanned_template_source_paths.is_empty() {
            break;
        }
        for template_source_path in unplanned_template_source_paths {
            load_ui_source_document_once(
                &mut source_documents,
                &mut planned_source_paths,
                &template_source_path,
                load_context,
            )
            .await?;
        }
    }

    Ok(source_documents)
}

async fn load_ui_source_document_once(
    source_documents: &mut Vec<OrderedSourceDocument>,
    planned_source_paths: &mut BTreeSet<String>,
    source_path: &str,
    load_context: &mut LoadContext<'_>,
) -> io::Result<()> {
    let normalized_source_path = AssetPath::new(source_path).key();
    if !planned_source_paths.insert(normalized_source_path.clone()) {
        return Ok(());
    }
    let source_bytes = load_context
        .read_asset_bytes(normalized_source_path.clone())
        .await
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    source_documents.push(
        parse_blue_fang_source_document(AssetPath::new(&normalized_source_path), &source_bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?,
    );
    Ok(())
}

fn is_absent_classic_optional_ui_document(
    archives: &crate::asset_source::AssetArchives,
    source_path: &str,
) -> bool {
    archives.is_classic_edition()
        && [
            "ui/layout/animalfindbuttons.xml",
            "ui/layout/blankslot.xml",
            "ui/layout/pause.xml",
        ]
            .iter()
            .any(|path| source_path.eq_ignore_ascii_case(path))
        && archives.read_source(Path::new(source_path))
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_source::{
        create_bevy_asset_source_for_enabled_z2f_archives, tests::TestDirectory,
    };

    #[test]
    fn classic_missing_animal_overlay_is_optional_but_shell_is_not() -> io::Result<()> {
        let directory = TestDirectory::new()?;
        let archive = directory.archive("entities.z2f", &[("ui/layout/shell.xml", b"<root/>")])?;
        let (_, archives) = create_bevy_asset_source_for_enabled_z2f_archives(vec![archive])?;
        assert!(is_absent_classic_optional_ui_document(&archives, "ui/layout/animalfindbuttons.xml"));
        assert!(is_absent_classic_optional_ui_document(&archives, "ui/layout/blankslot.xml"));
        assert!(is_absent_classic_optional_ui_document(&archives, "ui/layout/pause.xml"));
        assert!(!is_absent_classic_optional_ui_document(&archives, "ui/layout/shell.xml"));
        assert!(!is_absent_classic_optional_ui_document(&archives, "ui/layout/hotkeys.xml"));
        Ok(())
    }

    #[test]
    fn classic_present_overlay_and_uc_missing_overlay_are_not_skipped() -> io::Result<()> {
        let directory = TestDirectory::new()?;
        let path = "ui/layout/animalfindbuttons.xml";
        let classic = directory.archive("entities.z2f", &[(path, b"<root/>")])?;
        let (_, archives) = create_bevy_asset_source_for_enabled_z2f_archives(vec![classic])?;
        assert!(!is_absent_classic_optional_ui_document(&archives, path));
        let uc = directory.archive("x300_000.z2f", &[("ui/layout/shell.xml", b"<root/>")])?;
        let (_, archives) = create_bevy_asset_source_for_enabled_z2f_archives(vec![uc])?;
        assert!(!is_absent_classic_optional_ui_document(&archives, path));
        assert!(!is_absent_classic_optional_ui_document(&archives, "ui/layout/blankslot.xml"));
        assert!(!is_absent_classic_optional_ui_document(&archives, "ui/layout/pause.xml"));
        Ok(())
    }
}
