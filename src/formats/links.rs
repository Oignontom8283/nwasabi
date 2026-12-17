//! Liens à la place des contenus binaires. Partout où un format JSON attend des octets en base64 (`content` d'un
//! `.nfs` ou d'un `.nfd`, `nwa` et `data` de la partie `app` d'un `.nds`…), le document peut donner à la place un
//! texte `"link:…"` : l'adresse ou le chemin d'un fichier qui contient ces octets tels quels. (Le préfixe `base64:`,
//! facultatif, dit l'inverse : les octets eux-mêmes ; voir [`crate::json::base64_decode`].) Un `:` n'existe pas en
//! base64 : un lien ne peut pas être pris pour des octets.
//!
//! Le cœur ne télécharge rien et ne lit aucun fichier : c'est l'hôte qui suit les liens avant de lui donner le
//! document (l'émulateur web avec `fetch`, le serveur et la CLI avec `resolve_from`, présente avec les features `serve` et `cli`). [`resolve`] remplace chaque
//! lien par les octets en base64 ; un lien qui arrive quand même jusqu'au cœur donne un message clair (voir
//! [`link`]).

use crate::json::{self, Value};

/// Le préfixe d'un lien.
pub const LINK: &str = "link:";

/// L'adresse d'un lien : un texte qui commence par `link:`.
pub fn link(value: &Value) -> Option<&str> {
    value.as_str()?.strip_prefix(LINK)
}

/// Remplace chaque lien du document par le contenu que `fetch` donne pour son adresse, encodé en base64.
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

/// Vrai si le document contient au moins un lien.
pub fn has_links(document: &Value) -> bool {
    link(document).is_some()
        || match document {
            Value::Array(items) => items.iter().any(has_links),
            Value::Object(map) => map.values().any(has_links),
            _ => false,
        }
}

/// Suit les liens d'un document lu sur le disque : une adresse `http://` ou `https://` est téléchargée, tout autre
/// lien est un chemin, relatif au dossier `base` (celui du fichier JSON).
#[cfg(any(feature = "serve", feature = "cli"))]
pub fn resolve_from(document: &mut Value, base: &std::path::Path) -> Result<(), String> {
    resolve(document, &mut |url| {
        if url.starts_with("http://") || url.starts_with("https://") {
            download(url)
        } else {
            let path = base.join(url);
            std::fs::read(&path).map_err(|e| format!("lien {} : {e}", path.display()))
        }
    })
}

#[cfg(any(feature = "serve", feature = "cli"))]
fn download(url: &str) -> Result<Vec<u8>, String> {
    let fail = |e: ureq::Error| format!("lien {url} : {e}");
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
        let error =
            resolve(&mut d, &mut |url| Err(format!("lien {url} : introuvable"))).unwrap_err();
        assert_eq!(error, "lien absent.bin : introuvable");
    }

    #[cfg(any(feature = "serve", feature = "cli"))]
    #[test]
    fn paths_are_relative_to_the_json_file() {
        let dir = std::env::temp_dir().join(format!("nwasabi-links-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("corps.bin"), [7, 8]).unwrap();
        let mut d = doc(r#"{"content":"link:corps.bin"}"#);
        resolve_from(&mut d, &dir).unwrap();
        assert_eq!(d["content"], json::base64_encode(&[7, 8]));
        let mut missing = doc(r#"{"content":"link:absent.bin"}"#);
        assert!(
            resolve_from(&mut missing, &dir)
                .unwrap_err()
                .starts_with("lien ")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
