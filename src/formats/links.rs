//! Links in place of binary contents. Wherever a JSON format expects bytes in base64 (`content` of a
//! `.nfs` or a `.nfd`, `nwa` and `data` of the `app` part of a `.nds`...), the document can give instead a
//! `"link:..."` text: the address or path of a file that contains these bytes as they are. (The optional
//! `base64:` prefix says the opposite: the bytes themselves; see [`crate::json::base64_decode`].) A `:` does not exist in
//! base64: a link cannot be mistaken for bytes.
//!
//! The core downloads nothing and reads no file: it is the host that follows the links before giving it the
//! document (the web emulator with `fetch`, the server and the CLI with `resolve_from`, available with the `serve` and `cli` features). [`resolve`] replaces each
//! link with the bytes in base64; a link that still reaches the core gives a clear message (see
//! [`link`]).

use crate::json::{self, Value};

/// The prefix of a link.
pub const LINK: &str = "link:";

/// The address of a link: a text that starts with `link:`.
pub fn link(value: &Value) -> Option<&str> {
    value.as_str()?.strip_prefix(LINK)
}

/// Replaces each link of the document with the content that `fetch` gives for its address, encoded in base64.
pub fn resolve(
    document: &mut Value,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    if let Some(url) = link(document) {
        let bytes = fetch(url)?;
        *document = Value::String(json::base64_encode(&bytes));
        return Ok(());
    }
    match document {
        Value::Array(items) => items.iter_mut().try_for_each(|item| resolve(item, fetch)),
        Value::Object(map) => map.values_mut().try_for_each(|item| resolve(item, fetch)),
        _ => Ok(()),
    }
}

/// True if the document contains at least one link.
pub fn has_links(document: &Value) -> bool {
    link(document).is_some()
        || match document {
            Value::Array(items) => items.iter().any(has_links),
            Value::Object(map) => map.values().any(has_links),
            _ => false,
        }
}

/// Follows the links of a document read from disk: an `http://` or `https://` address is downloaded, any other
/// link is a path, relative to the folder `base` (that of the JSON file).
#[cfg(any(feature = "serve", feature = "cli"))]
pub fn resolve_from(document: &mut Value, base: &std::path::Path) -> Result<(), String> {
    resolve(document, &mut |url| {
        if url.starts_with("http://") || url.starts_with("https://") {
            download(url)
        } else {
            let path = base.join(url);
            std::fs::read(&path).map_err(|e| format!("link {}: {e}", path.display()))
        }
    })
}

#[cfg(any(feature = "serve", feature = "cli"))]
fn download(url: &str) -> Result<Vec<u8>, String> {
    let fail = |e: ureq::Error| format!("link {url}: {e}");
    ureq::get(url)
        .call()
        .map_err(fail)?
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Value {
        json::parse(text).unwrap()
    }

    #[test]
    fn a_link_is_a_text_starting_with_link() {
        assert_eq!(link(&doc(r#""link:a.bin""#)), Some("a.bin"));
        assert_eq!(
            link(&doc(r#""link:https://x.org/a.bin""#)),
            Some("https://x.org/a.bin")
        );
        assert_eq!(link(&doc(r#""AQID""#)), None);
        assert_eq!(link(&doc(r#""base64:AQID""#)), None);
        assert_eq!(link(&doc(r#"{"url":"a.bin"}"#)), None);
    }

    #[test]
    fn every_link_is_replaced_by_base64_at_any_depth() {
        let mut d = doc(
            r#"{"nfs":1,"files":[{"name":"a","content":"link:a.bin"},{"name":"b","content":"AA=="}]}"#,
        );
        assert!(has_links(&d));
        let mut asked = Vec::new();
        resolve(&mut d, &mut |url| {
            asked.push(url.to_owned());
            Ok(vec![1, 2, 3])
        })
        .unwrap();
        assert_eq!(asked, ["a.bin"]);
        assert_eq!(d["files"][0]["content"], "AQID");
        assert_eq!(d["files"][1]["content"], "AA==");
        assert!(!has_links(&d));
    }

    #[test]
    fn a_failed_link_stops_with_its_message() {
        let mut d = doc(r#"{"content":"link:absent.bin"}"#);
        let error = resolve(&mut d, &mut |url| Err(format!("link {url}: not found"))).unwrap_err();
        assert_eq!(error, "link absent.bin: not found");
    }

    #[cfg(any(feature = "serve", feature = "cli"))]
    #[test]
    fn paths_are_relative_to_the_json_file() {
        let dir = std::env::temp_dir().join(format!("nwasabi-links-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("body.bin"), [7, 8]).unwrap();
        let mut d = doc(r#"{"content":"link:body.bin"}"#);
        resolve_from(&mut d, &dir).unwrap();
        assert_eq!(d["content"], json::base64_encode(&[7, 8]));
        let mut missing = doc(r#"{"content":"link:absent.bin"}"#);
        assert!(
            resolve_from(&mut missing, &dir)
                .unwrap_err()
                .starts_with("link ")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
