use crate::IndexedPoint;
use crate::QdrantSecurity;
use crate::StoreError;
use crate::VectorHit;
use crate::VectorIndex;
use crate::security::HTTPS_SCHEME_PREFIX;
use async_trait::async_trait;
use qdrant_client::Payload;
use qdrant_client::Qdrant;
use qdrant_client::QdrantError;
use qdrant_client::qdrant::Condition;
use qdrant_client::qdrant::CreateCollectionBuilder;
use qdrant_client::qdrant::DeletePointsBuilder;
use qdrant_client::qdrant::Distance;
use qdrant_client::qdrant::Filter;
use qdrant_client::qdrant::PointStruct;
use qdrant_client::qdrant::PointsIdsList;
use qdrant_client::qdrant::SearchPointsBuilder;
use qdrant_client::qdrant::UpsertPointsBuilder;
use qdrant_client::qdrant::VectorParamsBuilder;
use uuid::Uuid;

const PAYLOAD_TENANT_ID: &str = "tenant_id";
const PAYLOAD_USER_ID: &str = "user_id";
const PAYLOAD_TEMPLATE_ID: &str = "template_id";
const GRPC_CODE_NOT_FOUND: i32 = 5;

fn failure(error: impl std::fmt::Display) -> StoreError {
    StoreError::Index(error.to_string())
}

fn is_not_found(error: &QdrantError) -> bool {
    matches!(
        error,
        QdrantError::ResponseError { status } if i32::from(status.code()) == GRPC_CODE_NOT_FOUND
    )
}

/// [`VectorIndex`] on Qdrant, cosine distance. The payload carries only ids.
pub struct QdrantIndex {
    client: Qdrant,
}

impl std::fmt::Debug for QdrantIndex {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("QdrantIndex")
    }
}

impl QdrantIndex {
    pub fn connect(url: &str) -> Result<Self, StoreError> {
        let client = Qdrant::from_url(url).build().map_err(failure)?;

        Ok(Self { client })
    }

    /// Connects with an API key and TLS requirement, see [`QdrantSecurity`]. The key is
    /// never logged.
    #[tracing::instrument(skip_all, fields(https = url.starts_with(HTTPS_SCHEME_PREFIX)))]
    pub fn connect_with(
        url: &str,
        security: &QdrantSecurity,
    ) -> Result<Self, StoreError> {
        security.check(url)?;

        let client = Qdrant::from_url(url)
            .api_key(security.api_key_value())
            .build()
            .map_err(failure)?;

        Ok(Self { client })
    }
}

#[async_trait]
impl VectorIndex for QdrantIndex {
    #[tracing::instrument(skip_all, fields(collection = %collection, dimension = dimension))]
    async fn ensure_collection(
        &self,
        collection: &str,
        dimension: u32,
    ) -> Result<(), StoreError> {
        if self
            .client
            .collection_exists(collection)
            .await
            .map_err(failure)?
        {
            return Ok(());
        }

        self.client
            .create_collection(CreateCollectionBuilder::new(collection).vectors_config(
                VectorParamsBuilder::new(u64::from(dimension), Distance::Cosine),
            ))
            .await
            .map_err(failure)?;

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(collection = %collection, template_id = %point.template_id))]
    async fn upsert(
        &self,
        collection: &str,
        point: &IndexedPoint,
    ) -> Result<(), StoreError> {
        let mut payload = Payload::new();

        payload.insert(PAYLOAD_TENANT_ID, point.tenant_id.to_string());
        payload.insert(PAYLOAD_USER_ID, point.user_id.to_string());
        payload.insert(PAYLOAD_TEMPLATE_ID, point.template_id.to_string());

        let qdrant_point =
            PointStruct::new(point.template_id.to_string(), point.vector.clone(), payload);

        self.client
            .upsert_points(UpsertPointsBuilder::new(collection, vec![qdrant_point]).wait(true))
            .await
            .map_err(failure)?;

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(collection = %collection, limit = limit))]
    async fn search(
        &self,
        collection: &str,
        tenant_id: Uuid,
        vector: &[f32],
        limit: u64,
    ) -> Result<Vec<VectorHit>, StoreError> {
        // Only the tenant is filtered here: whether a template's user is active is decided by
        // PostgreSQL afterwards, so a status in the payload would only go stale.
        let filter = Filter::must([Condition::matches(PAYLOAD_TENANT_ID, tenant_id.to_string())]);
        let response = match self
            .client
            .search_points(
                SearchPointsBuilder::new(collection, vector.to_vec(), limit)
                    .filter(filter)
                    .with_payload(true),
            )
            .await
        {
            Ok(response) => response,
            Err(error) if is_not_found(&error) => return Ok(Vec::new()),
            Err(error) => return Err(failure(error)),
        };

        response
            .result
            .into_iter()
            .map(|hit| {
                let text = |key: &str| {
                    hit.payload
                        .get(key)
                        .and_then(|value| value.as_str())
                        .and_then(|value| Uuid::parse_str(value).ok())
                        .ok_or_else(|| failure(format!("point without {key}")))
                };

                Ok(VectorHit {
                    template_id: text(PAYLOAD_TEMPLATE_ID)?,
                    user_id: text(PAYLOAD_USER_ID)?,
                    score: hit.score,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip_all, fields(collection = %collection, templates = template_ids.len()))]
    async fn remove(
        &self,
        collection: &str,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        if template_ids.is_empty()
            || !self
                .client
                .collection_exists(collection)
                .await
                .map_err(failure)?
        {
            return Ok(());
        }

        let ids = PointsIdsList {
            ids: template_ids
                .iter()
                .map(|id| id.to_string().into())
                .collect(),
        };

        self.client
            .delete_points(DeletePointsBuilder::new(collection).points(ids).wait(true))
            .await
            .map_err(failure)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[test]
    fn non_response_qdrant_errors_are_not_treated_as_missing_collection() {
        assert!(!is_not_found(&QdrantError::ConversionError(
            "bad vector".to_owned()
        )));
        assert!(!is_not_found(&QdrantError::NoSnapshotFound(
            "face_templates".to_owned()
        )));
        assert!(!is_not_found(&QdrantError::Io(io::Error::new(
            io::ErrorKind::ConnectionRefused,
            "refused"
        ))));
    }
}
