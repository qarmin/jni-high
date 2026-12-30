//! The helpers of `jni-high` that need a manifest component, so that their Java classes must be in the application's
//! own `classes.dex`: their sources and manifest fragments travel with this crate.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{DexError, compile_dex};

const MEDIA_SERVICE_PATH: &str = "io/github/jni_high/media/MediaService.java";
const MEDIA_SERVICE: &str = include_str!("../components/media/io/github/jni_high/media/MediaService.java");
const MEDIA_FRAGMENT: &str = include_str!("../components/media/media.xml");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    /// `jni_high::android::media`: the playback service with a media session and a notification.
    Media,
}

impl Component {
    pub const ALL: [Self; 1] = [Self::Media];

    /// The name used on the command line of `jni-high-apk`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Media => "media",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|component| component.name() == name)
    }

    /// Permissions, features and the `<application>` children the component needs, for [`crate::manifest::merge`].
    pub fn manifest_fragment(self) -> &'static str {
        match self {
            Self::Media => MEDIA_FRAGMENT,
        }
    }

    fn sources(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Media => &[(MEDIA_SERVICE_PATH, MEDIA_SERVICE)],
        }
    }
}

/// Writes the Java sources of the components below `dir`, in their package directories.
///
/// # Errors
///
/// A directory or a file that cannot be written.
pub fn write_sources(components: &[Component], dir: &Path) -> io::Result<()> {
    for component in components {
        for (path, text) in component.sources() {
            let target = dir.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(target, text)?;
        }
    }
    Ok(())
}

/// Compiles the components into one DEX at `out_path` (the application's `classes.dex`); the sources go to a
/// directory next to it.
///
/// # Errors
///
/// As [`compile_dex`], and a source that cannot be written.
pub fn compile_components(components: &[Component], out_path: &Path) -> Result<(), DexError> {
    let sources: PathBuf = out_path.with_extension("src");
    write_sources(components, &sources).map_err(|source| DexError::Io {
        path: sources.clone(),
        source,
    })?;
    compile_dex(&sources, out_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_are_found_by_their_names() {
        for component in Component::ALL {
            assert_eq!(Component::from_name(component.name()), Some(component));
        }
        assert_eq!(Component::from_name("nothing"), None);
    }

    #[test]
    fn every_fragment_is_a_fragment_the_merge_accepts() {
        let base = r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="x"><application></application></manifest>"#;
        for component in Component::ALL {
            let merged = crate::manifest::merge(base, &[component.manifest_fragment()]).unwrap();
            assert!(merged.contains("MediaService"), "{merged}");
        }
    }
}
