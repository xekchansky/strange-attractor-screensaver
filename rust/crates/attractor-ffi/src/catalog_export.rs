//! The runnable catalog as JSON, shared by the Android picker and the C ABI.

use std::error::Error;
use std::fmt;

use attractor_shell::selection;
use serde::{Deserialize, Serialize};

/// Why the catalog could not be exported.
#[derive(Debug)]
pub enum CatalogExportError {
    /// The bundled catalog cannot be read.
    Catalog(selection::SelectionError),
    /// The catalog cannot be written as JSON.
    Encode(serde_json::Error),
}

impl fmt::Display for CatalogExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalog(error) => write!(formatter, "{error}"),
            Self::Encode(error) => write!(formatter, "cannot encode the catalog: {error}"),
        }
    }
}

impl Error for CatalogExportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Catalog(error) => Some(error),
            Self::Encode(error) => Some(error),
        }
    }
}

/// One entry of the catalog a picker lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogChoice<'a> {
    /// Stable identifier the settings store.
    pub id: &'a str,
    /// Human-readable name.
    pub name: &'a str,
}

/// The catalog a picker lists, as a JSON array of `{"id", "name"}` objects in
/// catalog order.
///
/// The list comes from the same validated catalog the player draws from, so
/// a picker cannot offer an attractor the player would refuse.
pub fn catalog_json() -> Result<String, CatalogExportError> {
    let catalog = selection::validated_catalog().map_err(CatalogExportError::Catalog)?;
    let choices: Vec<CatalogChoice<'_>> = catalog
        .iter()
        .map(|descriptor| CatalogChoice {
            id: &descriptor.id,
            name: &descriptor.name,
        })
        .collect();
    serde_json::to_string(&choices).map_err(CatalogExportError::Encode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use attractor_shell::selection;

    #[test]
    fn the_export_matches_the_validated_catalog() {
        let catalog = selection::validated_catalog().expect("the bundled catalog is runnable");
        let json = catalog_json().expect("the catalog exports");
        let choices: Vec<CatalogChoice<'_>> = serde_json::from_str(&json).expect("decodes");
        let expected: Vec<(&str, &str)> = catalog
            .iter()
            .map(|descriptor| (descriptor.id.as_str(), descriptor.name.as_str()))
            .collect();
        let actual: Vec<(&str, &str)> = choices
            .iter()
            .map(|choice| (choice.id, choice.name))
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn the_export_is_an_id_name_array() {
        let value: serde_json::Value =
            serde_json::from_str(&catalog_json().expect("the catalog exports")).expect("decodes");
        let first = &value.as_array().expect("an array")[0];
        assert!(first["id"].is_string());
        assert!(first["name"].is_string());
    }
}
