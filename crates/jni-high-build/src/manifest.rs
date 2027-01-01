//! Merging manifest fragments into the manifest of an application.
//!
//! A fragment is the XML a helper needs: `uses-permission` and `uses-feature` elements, and an `application` element
//! whose children (a `service`, a `receiver`, a `provider`) are added to the application of the manifest. Elements the
//! base already has, by tag and `android:name`, are not added twice.

use std::ops::Range;

const ANDROID_NAMESPACE: &str = "http://schemas.android.com/apk/res/android";
const NAME_ATTRIBUTE: &str = "name";
const APPLICATION: &str = "application";
const WRAPPER: &str = "fragment";
const DEDUPLICATED: [&str; 2] = ["uses-permission", "uses-feature"];

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("the manifest is not valid XML: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("the manifest has no <application> element with content (write `<application>...</application>`)")]
    NoApplication,
}

/// One piece taken out of a fragment: where it goes and its XML text.
struct Piece {
    tag: String,
    name: Option<String>,
    text: String,
}

fn name_of(node: roxmltree::Node<'_, '_>) -> Option<String> {
    node.attribute((ANDROID_NAMESPACE, NAME_ATTRIBUTE)).map(str::to_owned)
}

fn pieces(fragment: &str) -> Result<(Vec<Piece>, Vec<Piece>), ManifestError> {
    let wrapped = format!("<{WRAPPER} xmlns:android=\"{ANDROID_NAMESPACE}\">{fragment}</{WRAPPER}>");
    let document = roxmltree::Document::parse(&wrapped)?;
    let mut top = Vec::new();
    let mut inside = Vec::new();
    let piece = |node: roxmltree::Node<'_, '_>| Piece {
        tag: node.tag_name().name().to_owned(),
        name: name_of(node),
        text: wrapped.get(node.range()).unwrap_or_default().to_owned(),
    };
    for node in document.root_element().children().filter(roxmltree::Node::is_element) {
        if node.tag_name().name() == APPLICATION {
            inside.extend(node.children().filter(roxmltree::Node::is_element).map(piece));
        } else {
            top.push(piece(node));
        }
    }
    Ok((top, inside))
}

fn has(base: &roxmltree::Document<'_>, piece: &Piece) -> bool {
    DEDUPLICATED.contains(&piece.tag.as_str())
        && base
            .root_element()
            .children()
            .filter(roxmltree::Node::is_element)
            .any(|node| node.tag_name().name() == piece.tag && name_of(node).is_some() && name_of(node) == piece.name)
}

fn insert(text: &mut String, at: usize, pieces: &[&Piece]) {
    let mut block = String::new();
    for piece in pieces {
        block.push_str("    ");
        block.push_str(&piece.text);
        block.push('\n');
    }
    text.insert_str(at, &block);
}

/// The element `<application>` of `base`: where it starts, and where its closing tag starts.
fn application_range(base: &roxmltree::Document<'_>, text: &str) -> Result<(Range<usize>, usize), ManifestError> {
    let node = base
        .root_element()
        .children()
        .find(|node| node.is_element() && node.tag_name().name() == APPLICATION)
        .ok_or(ManifestError::NoApplication)?;
    let range = node.range();
    let close = text
        .get(range.clone())
        .and_then(|element| element.rfind("</"))
        .map(|at| range.start + at)
        .ok_or(ManifestError::NoApplication)?;
    Ok((range, close))
}

/// Adds the elements of every fragment to `base`: permissions and features before `<application>`, the children of the
/// fragments' `<application>` at its end.
///
/// # Errors
///
/// A manifest or a fragment that is not XML, or a manifest whose `<application>` has no closing tag.
pub fn merge(base: &str, fragments: &[&str]) -> Result<String, ManifestError> {
    let document = roxmltree::Document::parse(base)?;
    let mut top = Vec::new();
    let mut inside = Vec::new();
    for fragment in fragments {
        let (fragment_top, fragment_inside) = pieces(fragment)?;
        top.extend(fragment_top);
        inside.extend(fragment_inside);
    }
    let seen = |chosen: &[&Piece], piece: &Piece| {
        chosen
            .iter()
            .any(|other| other.tag == piece.tag && other.name.is_some() && other.name == piece.name)
    };
    let mut new_top: Vec<&Piece> = Vec::new();
    for piece in &top {
        if !has(&document, piece) && !seen(&new_top, piece) {
            new_top.push(piece);
        }
    }
    let mut new_inside: Vec<&Piece> = Vec::new();
    for piece in &inside {
        let duplicate = document
            .descendants()
            .any(|node| node.is_element() && node.tag_name().name() == piece.tag && name_of(node) == piece.name)
            && piece.name.is_some();
        if !duplicate && !seen(&new_inside, piece) {
            new_inside.push(piece);
        }
    }
    let (application, close) = application_range(&document, base)?;
    let mut merged = base.to_owned();
    insert(&mut merged, close, &new_inside);
    insert(&mut merged, application.start, &new_top);
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.example">
    <uses-permission android:name="android.permission.WAKE_LOCK" />
    <application android:label="Example">
        <activity android:name="android.app.NativeActivity" />
    </application>
</manifest>
"#;

    const FRAGMENT: &str = r#"<uses-permission android:name="android.permission.WAKE_LOCK" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
<application>
    <service android:name="a.B" android:exported="false" />
</application>"#;

    #[test]
    fn a_fragment_adds_its_permissions_and_components_once() {
        let merged = merge(BASE, &[FRAGMENT, FRAGMENT]).unwrap();
        assert_eq!(merged.matches("WAKE_LOCK").count(), 1);
        assert_eq!(merged.matches("FOREGROUND_SERVICE").count(), 1);
        assert_eq!(merged.matches("a.B").count(), 1);
        let document = roxmltree::Document::parse(&merged).unwrap();
        let application = document
            .root_element()
            .children()
            .find(|node| node.tag_name().name() == APPLICATION)
            .unwrap();
        let names: Vec<_> = application
            .children()
            .filter(roxmltree::Node::is_element)
            .map(|node| node.tag_name().name().to_owned())
            .collect();
        assert_eq!(names, ["activity", "service"]);
        assert!(merged.find("FOREGROUND_SERVICE").unwrap() < merged.find("<application").unwrap());
    }

    #[test]
    fn a_service_the_manifest_has_is_not_added_again() {
        let base = BASE.replace("<activity", "<service android:name=\"a.B\" /><activity");
        let merged = merge(&base, &[FRAGMENT]).unwrap();
        assert_eq!(merged.matches("a.B").count(), 1);
    }

    #[test]
    fn a_manifest_without_an_application_is_refused() {
        let base = r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" />"#;
        assert!(matches!(merge(base, &[FRAGMENT]), Err(ManifestError::NoApplication)));
    }

    #[test]
    fn invalid_xml_is_an_error() {
        assert!(matches!(merge("<manifest>", &[FRAGMENT]), Err(ManifestError::Xml(_))));
    }
}
