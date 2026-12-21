//! Nwasabi file formats: the calculator files (`.nfs`) and the state of an
//! emulation (`.nds`), the bytes to place in flash (`.nfd`). The public specifications are in `docs/fr/reference/formats/`. (The key mapping,
//! `.nmk`, is in `keymap`.)

pub mod links;
pub mod nds;
pub mod nfd;
pub mod nfs;
pub mod nrp;

use crate::json::Value;

/// A field of a document, with a readable error if it is missing.
pub(crate) fn field<'a>(value: &'a Value, name: &str) -> Result<&'a Value, String> {
    value
        .get(name)
        .ok_or_else(|| format!("missing field `{name}`"))
}

pub(crate) fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    field(value, name)?
        .as_str()
        .ok_or_else(|| format!("`{name}`: text expected"))
}

pub(crate) fn base64(value: &Value, name: &str) -> Result<Vec<u8>, String> {
    if let Some(url) = links::link(field(value, name)?) {
        return Err(format!(
            "`{name}`: the link {url} was not loaded (it is the host's job to follow links)"
        ));
    }
    crate::json::base64_decode(text(value, name)?)
        .ok_or_else(|| format!("`{name}`: invalid content (base64 expected)"))
}

pub(crate) fn number(value: &Value, name: &str) -> Result<u64, String> {
    field(value, name)?
        .as_u64()
        .ok_or_else(|| format!("`{name}`: a positive integer is expected"))
}

pub(crate) fn number32(value: &Value, name: &str) -> Result<u32, String> {
    u32::try_from(number(value, name)?).map_err(|_| format!("`{name}`: value too large"))
}

pub(crate) fn boolean(value: &Value, name: &str) -> Result<bool, String> {
    field(value, name)?
        .as_bool()
        .ok_or_else(|| format!("`{name}`: true or false is expected"))
}

#[cfg(test)]
mod tests;
