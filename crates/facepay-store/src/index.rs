use crate::StoreError;
use async_trait::async_trait;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct IndexedPoint {
    pub template_id: Uuid,
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub vector: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VectorHit {
    pub template_id: Uuid,
    pub user_id: Uuid,
    /// Cosine similarity.
    pub score: f32,
}

/// Face vectors, one collection per model version.
#[async_trait]
pub trait VectorIndex: Send + Sync + 'static {
    async fn ensure_collection(
        &self,
        collection: &str,
        dimension: u32,
    ) -> Result<(), StoreError>;

    async fn upsert(
        &self,
        collection: &str,
        point: &IndexedPoint,
    ) -> Result<(), StoreError>;

    /// The nearest active vectors of one tenant, best first. An unknown collection is an
    /// empty gallery, not an error.
    async fn search(
        &self,
        collection: &str,
        tenant_id: Uuid,
        vector: &[f32],
        limit: u64,
    ) -> Result<Vec<VectorHit>, StoreError>;

    async fn remove(
        &self,
        collection: &str,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError>;
}

const COLLECTION_PREFIX: &str = "face_templates";

/// `face_templates__<model_id>__<model_version>`, lower-case, `[a-z0-9_]` only.
pub fn collection_name(
    model_id: &str,
    model_version: &str,
) -> String {
    let slug = |text: &str| -> String {
        text.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect()
    };

    format!(
        "{COLLECTION_PREFIX}__{}__{}",
        slug(model_id),
        slug(model_version)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_names_are_safe_and_stable() {
        assert_eq!(
            collection_name("SFace", "2021dec"),
            "face_templates__sface__2021dec"
        );
        assert_eq!(
            collection_name("aura face", "1.0/a"),
            "face_templates__aura_face__1_0_a"
        );
    }
}
