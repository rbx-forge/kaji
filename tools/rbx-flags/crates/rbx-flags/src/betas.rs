//! Studio's beta features (File > Beta Features), as the registry holds them.
//!
//! The value decodes to
//! `{ betaFeaturesMap = { schemaVersion, enrolled, allBetaFeatures = { <Id> = { enabled, date, carryover?, optout? } } } }`.
//! Only `enabled` and `date` are ever changed; every other field, and every
//! beta this crate is not asked about, is written back as it was.

use crate::qvariant::{self, QVariant};
use crate::Error;

const ROOT: &str = "betaFeaturesMap";
const FEATURES: &str = "allBetaFeatures";
const ENABLED: &str = "enabled";
const DATE: &str = "date";

/// The decoded `BetaFeatureInformation` value.
#[derive(Debug, Clone)]
pub struct Betas {
    raw: Vec<u8>,
    root: QVariant,
}

fn features(root: &QVariant) -> Result<&Vec<(String, QVariant)>, Error> {
    let QVariant::Map(top) = root else {
        return Err(Error::Betas("the beta features are not a map".into()));
    };
    let Some(QVariant::Map(inner)) = qvariant::get(top, ROOT) else {
        return Err(Error::Betas(format!("no {ROOT} map in the beta features")));
    };
    let Some(QVariant::Map(features)) = qvariant::get(inner, FEATURES) else {
        return Err(Error::Betas(format!(
            "no {FEATURES} map in the beta features"
        )));
    };
    Ok(features)
}

fn features_mut(root: &mut QVariant) -> Result<&mut Vec<(String, QVariant)>, Error> {
    let QVariant::Map(top) = root else {
        return Err(Error::Betas("the beta features are not a map".into()));
    };
    let Some(QVariant::Map(inner)) = qvariant::get_mut(top, ROOT) else {
        return Err(Error::Betas(format!("no {ROOT} map in the beta features")));
    };
    let Some(QVariant::Map(features)) = qvariant::get_mut(inner, FEATURES) else {
        return Err(Error::Betas(format!(
            "no {FEATURES} map in the beta features"
        )));
    };
    Ok(features)
}

fn is_enabled(feature: &QVariant) -> bool {
    match feature {
        QVariant::Map(entries) => {
            matches!(qvariant::get(entries, ENABLED), Some(QVariant::Bool(true)))
        }
        _ => false,
    }
}

impl Betas {
    /// Reads the registry value, refusing one that would not be written back
    /// byte for byte or that lacks the beta map.
    pub fn from_registry(raw: &[u8]) -> Result<Self, Error> {
        let root = qvariant::decode_registry(raw)?;
        features(&root)?;
        Ok(Self {
            raw: raw.to_vec(),
            root,
        })
    }

    /// The bytes as read.
    pub fn raw(&self) -> &[u8] {
        &self.raw
    }

    /// The value to write back.
    pub fn to_registry(&self) -> Vec<u8> {
        qvariant::encode_registry(&self.root)
    }

    /// Every beta Studio lists, with whether it is on, sorted by id.
    pub fn list(&self) -> Vec<(String, bool)> {
        let mut list: Vec<(String, bool)> = features(&self.root)
            .map(|features| {
                features
                    .iter()
                    .map(|(id, feature)| (id.clone(), is_enabled(feature)))
                    .collect()
            })
            .unwrap_or_default();
        list.sort();
        list
    }

    /// Whether `id` is on; `None` when Studio does not list it.
    pub fn enabled(&self, id: &str) -> Option<bool> {
        features(&self.root)
            .ok()
            .and_then(|features| qvariant::get(features, id))
            .map(is_enabled)
    }

    /// Turns `id` on or off and stamps its `date` with `now`, as Studio does
    /// when the box is ticked. Its other fields are kept. An id Studio does
    /// not list is an error: Studio lists every beta it has, and a new one
    /// appears after Studio has run once since the update that brought it.
    pub fn set_enabled(&mut self, id: &str, enabled: bool, now: &str) -> Result<bool, Error> {
        if self.enabled(id).is_none() {
            return Err(self.unknown(id));
        }
        if self.enabled(id) == Some(enabled) {
            return Ok(false);
        }
        let features = features_mut(&mut self.root)?;
        let Some(QVariant::Map(entries)) = qvariant::get_mut(features, id) else {
            return Err(Error::Betas(format!("beta `{id}` is not a map")));
        };
        qvariant::set(entries, ENABLED, QVariant::Bool(enabled));
        qvariant::set(entries, DATE, QVariant::String(Some(now.to_string())));
        Ok(true)
    }

    /// The error for an id Studio does not list, naming the ones it does.
    pub fn unknown(&self, id: &str) -> Error {
        let known: Vec<String> = self.list().into_iter().map(|(id, _)| id).collect();
        Error::Config(format!(
            "Studio lists no beta feature `{id}`. If it is new, open Studio once since the \
             update that brought it, so Studio lists it. The ids Studio lists: {}",
            known.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qvariant::tests::sample_betas;
    use crate::qvariant::wrap_registry;

    fn betas() -> Betas {
        Betas::from_registry(&wrap_registry(&sample_betas())).unwrap()
    }

    #[test]
    fn lists_every_beta_sorted_with_its_state() {
        assert_eq!(
            betas().list(),
            vec![
                ("AnimatedImages".to_string(), false),
                ("MVAlphaMode".to_string(), false),
                ("PlaytestSubagent".to_string(), true),
                ("VideoApi".to_string(), false),
            ]
        );
    }

    #[test]
    fn unchanged_betas_write_back_the_bytes_read() {
        let betas = betas();
        assert_eq!(betas.to_registry(), betas.raw());
    }

    #[test]
    fn flipping_a_beta_changes_enabled_and_date_and_keeps_the_rest() {
        let mut betas = betas();
        assert!(betas
            .set_enabled("MVAlphaMode", true, "2026-12-09T10:00:00Z")
            .unwrap());
        assert!(!betas
            .set_enabled("MVAlphaMode", true, "2026-12-09T11:00:00Z")
            .unwrap());
        let again = Betas::from_registry(&betas.to_registry()).unwrap();
        assert_eq!(again.enabled("MVAlphaMode"), Some(true));
        assert_eq!(again.enabled("VideoApi"), Some(false));
        let features = features(&again.root).unwrap();
        let Some(QVariant::Map(entries)) = qvariant::get(features, "MVAlphaMode") else {
            panic!("no MVAlphaMode map");
        };
        assert_eq!(qvariant::get(entries, "optout"), Some(&QVariant::Int(1)));
        assert_eq!(
            qvariant::get(entries, "date"),
            Some(&QVariant::String(Some("2026-12-09T10:00:00Z".into())))
        );
        // The other betas are byte for byte as they were: only one map changed.
        let before = betas_bytes_without("MVAlphaMode", &self::betas());
        let after = betas_bytes_without("MVAlphaMode", &again);
        assert_eq!(before, after);
    }

    fn betas_bytes_without(id: &str, betas: &Betas) -> Vec<u8> {
        let mut root = betas.root.clone();
        features_mut(&mut root).unwrap().retain(|(k, _)| k != id);
        qvariant::encode(&root)
    }

    #[test]
    fn an_unknown_id_is_refused_with_the_known_ones() {
        let mut betas = betas();
        let error = betas
            .set_enabled("NoSuchBeta", true, "2026-12-09T10:00:00Z")
            .unwrap_err()
            .to_string();
        assert!(error.contains("NoSuchBeta"), "{error}");
        assert!(error.contains("MVAlphaMode, PlaytestSubagent"), "{error}");
        assert_eq!(betas.to_registry(), betas.raw());
    }

    #[test]
    fn a_value_without_the_beta_map_is_refused() {
        let bytes = qvariant::tests::map(&[("other", qvariant::tests::boolean(true))]);
        assert!(Betas::from_registry(&wrap_registry(&bytes)).is_err());
    }

    #[test]
    fn a_beta_flipped_in_a_value_studio_wrote_changes_that_beta_alone() {
        let real = Betas::from_registry(qvariant::tests::STUDIO_WRITTEN).unwrap();
        assert_eq!(real.list().len(), 30);
        let mut changed = real.clone();
        assert!(changed
            .set_enabled("CreateAssetAsync", true, "2026-12-09T10:00:00Z")
            .unwrap());
        let again = Betas::from_registry(&changed.to_registry()).unwrap();
        assert_eq!(again.enabled("CreateAssetAsync"), Some(true));
        assert_eq!(
            betas_bytes_without("CreateAssetAsync", &real),
            betas_bytes_without("CreateAssetAsync", &again)
        );
    }
}
