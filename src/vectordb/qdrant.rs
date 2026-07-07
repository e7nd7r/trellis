use std::collections::HashMap;

use color_eyre::Result;
use qdrant_client::Qdrant;
use qdrant_client::qdrant::{
    Condition, CreateCollectionBuilder, DeletePointsBuilder, Distance as QdrantDistance,
    Filter as QdrantFilter, GetPointsBuilder, ListValue, PointId, PointStruct, Range,
    ScrollPointsBuilder, SearchPointsBuilder, Struct, UpsertPointsBuilder, Value as QdrantValue,
    VectorParamsBuilder, VectorsOutput, value, vectors_output,
};
use sha2::{Digest, Sha256};

use super::types::{ConditionType, Distance, Filter, Point, Query, SearchResult};
use super::{CollectionInfo, VectorDB};

const META_SUFFIX: &str = "__metadata";
const META_DIMENSION: u64 = 1;

/// Qdrant vector database backend.
///
/// Uses a namespace prefix to isolate collections from different projects
/// sharing the same Qdrant instance. All collection names are transparently
/// prefixed with `{namespace}__` on the wire but appear unprefixed to callers.
pub struct QdrantBackend {
    client: Qdrant,
    /// Prefix applied to all collection names: "{namespace}__"
    prefix: String,
}

impl QdrantBackend {
    /// Create a new Qdrant backend connected to the given gRPC URL.
    /// `namespace` is used to prefix all collection names for isolation.
    pub fn new(url: &str, api_key: Option<String>, namespace: &str) -> Result<Self> {
        let mut builder = Qdrant::from_url(url);
        if let Some(key) = api_key {
            builder = builder.api_key(key);
        }
        let client = builder.build()?;
        let prefix = format!("{namespace}__");
        let mut backend = Self { client, prefix };
        backend.ensure_meta_collection()?;
        Ok(backend)
    }

    /// Prefix a collection name for Qdrant storage.
    fn prefixed(&self, name: &str) -> String {
        format!("{}{}", self.prefix, name)
    }

    /// Strip the namespace prefix from a Qdrant collection name.
    fn unprefixed(&self, name: &str) -> Option<String> {
        name.strip_prefix(&self.prefix).map(|s| s.to_string())
    }

    /// The namespaced metadata collection name.
    fn meta_collection(&self) -> String {
        format!("{}{}", self.prefix, META_SUFFIX)
    }

    fn block_on<F: std::future::Future<Output = T>, T>(&self, f: F) -> T {
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
    }

    fn ensure_meta_collection(&mut self) -> Result<()> {
        let meta = self.meta_collection();
        let exists = self.block_on(self.client.collection_exists(&meta))?;
        if !exists {
            self.block_on(self.client.create_collection(
                CreateCollectionBuilder::new(meta).vectors_config(VectorParamsBuilder::new(
                    META_DIMENSION,
                    QdrantDistance::Cosine,
                )),
            ))?;
        }
        Ok(())
    }

    // =========================================================================
    // Metadata stored in __metadata collection
    // =========================================================================

    fn get_meta(&self, name: &str) -> Result<Option<Meta>> {
        let meta = self.meta_collection();
        let pid = str_to_point_id(name);
        let resp = self.block_on(
            self.client
                .get_points(GetPointsBuilder::new(meta, vec![pid]).with_payload(true)),
        )?;
        Ok(resp
            .result
            .first()
            .map(|p| Meta::from_qdrant_payload(&p.payload)))
    }

    fn set_meta(&self, name: &str, meta: &Meta) -> Result<()> {
        let mc = self.meta_collection();
        let pid = str_to_point_id(name);
        let point = PointStruct::new(pid, vec![0.0f32], meta.to_qdrant_payload());
        self.block_on(
            self.client
                .upsert_points(UpsertPointsBuilder::new(mc, vec![point])),
        )?;
        Ok(())
    }

    fn delete_meta(&self, name: &str) -> Result<()> {
        let meta = self.meta_collection();
        let pid = str_to_point_id(name);
        self.block_on(
            self.client
                .delete_points(DeletePointsBuilder::new(meta).points(vec![pid])),
        )?;
        Ok(())
    }
}

impl VectorDB for QdrantBackend {
    fn reset(&mut self) -> Result<()> {
        // Delete all collections belonging to this namespace
        let all = self.block_on(self.client.list_collections())?;
        for c in all.collections {
            if c.name.starts_with(&self.prefix) {
                self.block_on(self.client.delete_collection(&c.name))?;
            }
        }
        self.ensure_meta_collection()?;
        Ok(())
    }

    fn create_collection(
        &mut self,
        name: &str,
        dimension: usize,
        distance: Distance,
    ) -> Result<()> {
        let qname = self.prefixed(name);
        if self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' already exists",
                name
            ));
        }

        self.block_on(self.client.create_collection(
            CreateCollectionBuilder::new(&qname).vectors_config(VectorParamsBuilder::new(
                dimension as u64,
                to_qdrant_distance(distance),
            )),
        ))?;

        let now = now_unix();
        self.set_meta(
            name,
            &Meta {
                name: name.to_string(),
                dimension,
                distance,
                embedding_config_hash: String::new(),
                needs_reindex: false,
                last_reindex_at: None,
                content_type: "trello".to_string(),
                created_at: Some(now),
                updated_at: Some(now),
            },
        )?;

        Ok(())
    }

    fn delete_collection(&mut self, name: &str) -> Result<bool> {
        let qname = self.prefixed(name);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Ok(false);
        }
        self.block_on(self.client.delete_collection(&qname))?;
        self.delete_meta(name)?;
        Ok(true)
    }

    fn list_collections(&self) -> Result<Vec<String>> {
        let meta = self.meta_collection();
        let resp = self.block_on(self.client.list_collections())?;
        Ok(resp
            .collections
            .into_iter()
            .filter_map(|c| {
                if c.name == meta {
                    None
                } else {
                    self.unprefixed(&c.name)
                }
            })
            .collect())
    }

    fn collection_exists(&self, name: &str) -> Result<bool> {
        let qname = self.prefixed(name);
        Ok(self.block_on(self.client.collection_exists(&qname))?)
    }

    fn collection_info(&self, name: &str) -> Result<Option<CollectionInfo>> {
        if !self.collection_exists(name)? {
            return Ok(None);
        }

        let meta = self.get_meta(name)?;
        let count = self.count_points(name)?;

        if let Some(m) = meta {
            Ok(Some(CollectionInfo {
                name: name.to_string(),
                dimension: m.dimension,
                distance: m.distance,
                points_count: count,
                embedding_config_hash: m.embedding_config_hash,
                needs_reindex: m.needs_reindex,
                last_reindex_at: m.last_reindex_at,
                content_type: m.content_type,
                created_at: m.created_at,
                updated_at: m.updated_at,
            }))
        } else {
            Ok(Some(CollectionInfo {
                name: name.to_string(),
                dimension: 0,
                distance: Distance::Cosine,
                points_count: count,
                embedding_config_hash: String::new(),
                needs_reindex: true,
                last_reindex_at: None,
                content_type: String::new(),
                created_at: None,
                updated_at: None,
            }))
        }
    }

    fn upsert_point(&mut self, collection: &str, point: Point) -> Result<()> {
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }

        let qdrant_point = to_qdrant_point(&point);
        self.block_on(
            self.client
                .upsert_points(UpsertPointsBuilder::new(&qname, vec![qdrant_point])),
        )?;
        Ok(())
    }

    fn upsert_points(&mut self, collection: &str, points: Vec<Point>) -> Result<()> {
        if points.is_empty() {
            return Ok(());
        }
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }

        let qdrant_points: Vec<PointStruct> = points.iter().map(to_qdrant_point).collect();

        for chunk in qdrant_points.chunks(100) {
            self.block_on(
                self.client
                    .upsert_points(UpsertPointsBuilder::new(&qname, chunk.to_vec())),
            )?;
        }
        Ok(())
    }

    fn search(&self, collection: &str, query: &Query) -> Result<Vec<SearchResult>> {
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }

        let meta = self.get_meta(collection)?;
        let distance = meta
            .as_ref()
            .map(|m| m.distance)
            .unwrap_or(Distance::Cosine);
        let qdrant_filter = query.filter.as_ref().map(build_qdrant_filter);

        if let Some(ref vector) = query.vector {
            let limit = query.limit.unwrap_or(10) as u64;
            let mut builder = SearchPointsBuilder::new(&qname, vector.clone(), limit)
                .with_payload(true)
                .with_vectors(true);

            if let Some(filter) = qdrant_filter {
                builder = builder.filter(filter);
            }

            let resp = self.block_on(self.client.search_points(builder))?;

            let mut results: Vec<SearchResult> = resp
                .result
                .into_iter()
                .map(|scored| {
                    let original_id = get_str(&scored.payload, "__id");
                    let vector = extract_vector(&scored.vectors);
                    let payload = payload_to_json(&scored.payload);

                    SearchResult {
                        point: Point {
                            id: original_id,
                            vector,
                            payload: if payload.is_null() {
                                None
                            } else {
                                Some(payload)
                            },
                        },
                        score: normalize_score(scored.score, distance),
                    }
                })
                .collect();

            if let Some(threshold) = query.score_threshold {
                results.retain(|r| r.score >= threshold);
            }

            Ok(results)
        } else {
            // Filter-only query
            let limit = query.limit.unwrap_or(10000) as u32;
            let mut builder = ScrollPointsBuilder::new(&qname)
                .with_payload(true)
                .with_vectors(true)
                .limit(limit);

            if let Some(filter) = qdrant_filter {
                builder = builder.filter(filter);
            }

            let resp = self.block_on(self.client.scroll(builder))?;

            Ok(resp
                .result
                .into_iter()
                .map(|retrieved| {
                    let original_id = get_str(&retrieved.payload, "__id");
                    let vector = extract_vector(&retrieved.vectors);
                    let payload = payload_to_json(&retrieved.payload);

                    SearchResult {
                        point: Point {
                            id: original_id,
                            vector,
                            payload: if payload.is_null() {
                                None
                            } else {
                                Some(payload)
                            },
                        },
                        score: 1.0,
                    }
                })
                .collect())
        }
    }

    fn get_point(&self, collection: &str, id: &str) -> Result<Option<Point>> {
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }

        let pid = str_to_point_id(id);
        let resp = self.block_on(
            self.client.get_points(
                GetPointsBuilder::new(&qname, vec![pid])
                    .with_payload(true)
                    .with_vectors(true),
            ),
        )?;

        Ok(resp.result.first().map(|retrieved| {
            let vector = extract_vector(&retrieved.vectors);
            let payload = payload_to_json(&retrieved.payload);
            Point {
                id: id.to_string(),
                vector,
                payload: if payload.is_null() {
                    None
                } else {
                    Some(payload)
                },
            }
        }))
    }

    fn delete_point(&mut self, collection: &str, id: &str) -> Result<bool> {
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }

        let existed = self.get_point(collection, id)?.is_some();
        if existed {
            let pid = str_to_point_id(id);
            self.block_on(
                self.client
                    .delete_points(DeletePointsBuilder::new(&qname).points(vec![pid])),
            )?;
        }
        Ok(existed)
    }

    fn count_points(&self, collection: &str) -> Result<usize> {
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }
        let info = self.block_on(self.client.collection_info(&qname))?;
        Ok(info.result.and_then(|i| i.points_count).unwrap_or(0) as usize)
    }

    fn list_point_ids(&self, collection: &str) -> Result<Vec<String>> {
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }

        let mut all_ids = Vec::new();
        let mut offset: Option<PointId> = None;

        loop {
            let mut builder = ScrollPointsBuilder::new(&qname)
                .with_payload(true)
                .limit(100);

            if let Some(ref off) = offset {
                builder = builder.offset(off.clone());
            }

            let resp = self.block_on(self.client.scroll(builder))?;

            for point in &resp.result {
                all_ids.push(get_str(&point.payload, "__id"));
            }

            match resp.next_page_offset {
                Some(next) => offset = Some(next),
                None => break,
            }
        }

        Ok(all_ids)
    }

    fn clear_collection(&mut self, collection: &str) -> Result<()> {
        let qname = self.prefixed(collection);
        if !self.block_on(self.client.collection_exists(&qname))? {
            return Err(color_eyre::eyre::eyre!(
                "Collection '{}' does not exist",
                collection
            ));
        }

        let meta = self.get_meta(collection)?;
        self.block_on(self.client.delete_collection(&qname))?;

        if let Some(m) = meta {
            self.block_on(self.client.create_collection(
                CreateCollectionBuilder::new(&qname).vectors_config(VectorParamsBuilder::new(
                    m.dimension as u64,
                    to_qdrant_distance(m.distance),
                )),
            ))?;
        }

        Ok(())
    }

    fn set_needs_reindex(&mut self, name: &str, needs_reindex: bool) -> Result<()> {
        if let Some(mut meta) = self.get_meta(name)? {
            meta.needs_reindex = needs_reindex;
            meta.updated_at = Some(now_unix());
            self.set_meta(name, &meta)?;
        }
        Ok(())
    }

    fn update_config_hash(&mut self, name: &str, hash: &str) -> Result<()> {
        if let Some(mut meta) = self.get_meta(name)? {
            meta.embedding_config_hash = hash.to_string();
            meta.updated_at = Some(now_unix());
            self.set_meta(name, &meta)?;
        }
        Ok(())
    }

    fn mark_reindexed(&mut self, name: &str, config_hash: &str) -> Result<()> {
        if let Some(mut meta) = self.get_meta(name)? {
            let now = now_unix();
            meta.needs_reindex = false;
            meta.embedding_config_hash = config_hash.to_string();
            meta.last_reindex_at = Some(now);
            meta.updated_at = Some(now);
            self.set_meta(name, &meta)?;
        }
        Ok(())
    }
}

// =============================================================================
// Internal metadata struct
// =============================================================================

#[derive(Debug, Clone)]
struct Meta {
    name: String,
    dimension: usize,
    distance: Distance,
    embedding_config_hash: String,
    needs_reindex: bool,
    last_reindex_at: Option<i64>,
    content_type: String,
    created_at: Option<i64>,
    updated_at: Option<i64>,
}

impl Meta {
    fn from_qdrant_payload(payload: &HashMap<String, QdrantValue>) -> Self {
        let ct = get_str(payload, "content_type");
        Self {
            name: get_str(payload, "name"),
            dimension: get_int(payload, "dimension") as usize,
            distance: parse_distance(&get_str(payload, "distance")),
            embedding_config_hash: get_str(payload, "embedding_config_hash"),
            needs_reindex: get_bool(payload, "needs_reindex"),
            last_reindex_at: get_opt_int(payload, "last_reindex_at"),
            content_type: if ct.is_empty() {
                "trello".to_string()
            } else {
                ct
            },
            created_at: get_opt_int(payload, "created_at"),
            updated_at: get_opt_int(payload, "updated_at"),
        }
    }

    fn to_qdrant_payload(&self) -> HashMap<String, QdrantValue> {
        let mut p = HashMap::new();
        p.insert("name".into(), self.name.clone().into());
        p.insert("dimension".into(), (self.dimension as i64).into());
        p.insert("distance".into(), format_distance(self.distance).into());
        p.insert(
            "embedding_config_hash".into(),
            self.embedding_config_hash.clone().into(),
        );
        p.insert("needs_reindex".into(), self.needs_reindex.into());
        if let Some(ts) = self.last_reindex_at {
            p.insert("last_reindex_at".into(), ts.into());
        }
        p.insert("content_type".into(), self.content_type.clone().into());
        if let Some(ts) = self.created_at {
            p.insert("created_at".into(), ts.into());
        }
        if let Some(ts) = self.updated_at {
            p.insert("updated_at".into(), ts.into());
        }
        p
    }
}

// =============================================================================
// Point ID mapping
// =============================================================================

/// Derive a deterministic u64 point ID from a string using SHA-256.
fn str_to_point_id(id: &str) -> PointId {
    let hash = Sha256::digest(id.as_bytes());
    let num = u64::from_le_bytes(hash[..8].try_into().unwrap());
    PointId::from(num)
}

/// Build a PointStruct from our Point type.
/// Stores the original string ID in payload as `__id` for retrieval.
fn to_qdrant_point(point: &Point) -> PointStruct {
    let pid = str_to_point_id(&point.id);
    let mut payload = match &point.payload {
        Some(p) => json_to_qdrant_payload(p),
        None => HashMap::new(),
    };
    payload.insert("__id".to_string(), point.id.clone().into());
    PointStruct::new(pid, point.vector.clone(), payload)
}

// =============================================================================
// Distance helpers
// =============================================================================

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn to_qdrant_distance(d: Distance) -> QdrantDistance {
    match d {
        Distance::Cosine => QdrantDistance::Cosine,
        Distance::Euclidean => QdrantDistance::Euclid,
        Distance::Dot => QdrantDistance::Dot,
    }
}

fn parse_distance(s: &str) -> Distance {
    match s {
        "cosine" => Distance::Cosine,
        "euclidean" => Distance::Euclidean,
        "dot" => Distance::Dot,
        _ => Distance::Cosine,
    }
}

fn format_distance(d: Distance) -> &'static str {
    match d {
        Distance::Cosine => "cosine",
        Distance::Euclidean => "euclidean",
        Distance::Dot => "dot",
    }
}

/// Normalize Qdrant search score to [0, 1] where 1 = most similar.
fn normalize_score(score: f32, distance: Distance) -> f32 {
    match distance {
        Distance::Cosine => ((score + 1.0) / 2.0).clamp(0.0, 1.0),
        Distance::Euclidean => 1.0 / (1.0 + (-score).max(0.0)),
        Distance::Dot => ((score + 1.0) / 2.0).clamp(0.0, 1.0),
    }
}

// =============================================================================
// Payload conversion: serde_json::Value <-> Qdrant Value
// =============================================================================

fn json_to_qdrant_payload(value: &serde_json::Value) -> HashMap<String, QdrantValue> {
    match value {
        serde_json::Value::Object(map) => map
            .iter()
            .map(|(k, v)| (k.clone(), json_to_qdrant_value(v)))
            .collect(),
        _ => HashMap::new(),
    }
}

fn json_to_qdrant_value(value: &serde_json::Value) -> QdrantValue {
    match value {
        serde_json::Value::Null => QdrantValue {
            kind: Some(value::Kind::NullValue(0)),
        },
        serde_json::Value::Bool(b) => (*b).into(),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.into()
            } else if let Some(f) = n.as_f64() {
                f.into()
            } else {
                n.to_string().into()
            }
        }
        serde_json::Value::String(s) => s.clone().into(),
        serde_json::Value::Array(arr) => QdrantValue {
            kind: Some(value::Kind::ListValue(ListValue {
                values: arr.iter().map(json_to_qdrant_value).collect(),
            })),
        },
        serde_json::Value::Object(map) => QdrantValue {
            kind: Some(value::Kind::StructValue(Struct {
                fields: map
                    .iter()
                    .map(|(k, v)| (k.clone(), json_to_qdrant_value(v)))
                    .collect(),
            })),
        },
    }
}

/// Convert Qdrant payload to serde_json, filtering out internal `__` prefixed fields.
fn payload_to_json(payload: &HashMap<String, QdrantValue>) -> serde_json::Value {
    let map: serde_json::Map<String, serde_json::Value> = payload
        .iter()
        .filter(|(k, _)| !k.starts_with("__"))
        .map(|(k, v)| (k.clone(), qdrant_value_to_json(v)))
        .collect();
    if map.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::Value::Object(map)
    }
}

fn qdrant_value_to_json(value: &QdrantValue) -> serde_json::Value {
    match &value.kind {
        Some(value::Kind::NullValue(_)) => serde_json::Value::Null,
        Some(value::Kind::BoolValue(b)) => serde_json::Value::Bool(*b),
        Some(value::Kind::IntegerValue(i)) => serde_json::json!(*i),
        Some(value::Kind::DoubleValue(f)) => serde_json::json!(*f),
        Some(value::Kind::StringValue(s)) => serde_json::Value::String(s.clone()),
        Some(value::Kind::ListValue(list)) => {
            serde_json::Value::Array(list.values.iter().map(qdrant_value_to_json).collect())
        }
        Some(value::Kind::StructValue(s)) => {
            let map: serde_json::Map<String, serde_json::Value> = s
                .fields
                .iter()
                .map(|(k, v)| (k.clone(), qdrant_value_to_json(v)))
                .collect();
            serde_json::Value::Object(map)
        }
        None => serde_json::Value::Null,
    }
}

// =============================================================================
// Qdrant payload field getters
// =============================================================================

fn get_str(payload: &HashMap<String, QdrantValue>, key: &str) -> String {
    payload
        .get(key)
        .and_then(|v| match &v.kind {
            Some(value::Kind::StringValue(s)) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn get_int(payload: &HashMap<String, QdrantValue>, key: &str) -> i64 {
    payload
        .get(key)
        .and_then(|v| match &v.kind {
            Some(value::Kind::IntegerValue(i)) => Some(*i),
            _ => None,
        })
        .unwrap_or(0)
}

fn get_bool(payload: &HashMap<String, QdrantValue>, key: &str) -> bool {
    payload
        .get(key)
        .and_then(|v| match &v.kind {
            Some(value::Kind::BoolValue(b)) => Some(*b),
            _ => None,
        })
        .unwrap_or(false)
}

fn get_opt_int(payload: &HashMap<String, QdrantValue>, key: &str) -> Option<i64> {
    payload.get(key).and_then(|v| match &v.kind {
        Some(value::Kind::IntegerValue(i)) => Some(*i),
        _ => None,
    })
}

// =============================================================================
// Vector extraction
// =============================================================================

fn extract_vector(vectors: &Option<VectorsOutput>) -> Vec<f32> {
    match vectors {
        Some(VectorsOutput {
            vectors_options: Some(vectors_output::VectorsOptions::Vector(v)),
        }) => {
            // Use into_vector() to get the non-deprecated Vector, then extract data
            #[allow(deprecated)]
            v.data.clone()
        }
        _ => vec![],
    }
}

// =============================================================================
// Filter conversion
// =============================================================================

fn build_qdrant_filter(filter: &Filter) -> QdrantFilter {
    let mut must = Vec::new();
    let mut should = Vec::new();
    let mut must_not = Vec::new();

    for cond in &filter.must {
        match &cond.condition_type {
            ConditionType::Ne(v) => must_not.push(build_match_cond(&cond.field, v)),
            ConditionType::NotIn(vs) => must_not.push(build_in_cond(&cond.field, vs)),
            _ => must.push(to_qdrant_cond(&cond.field, &cond.condition_type)),
        }
    }

    for cond in &filter.should {
        should.push(to_qdrant_cond(&cond.field, &cond.condition_type));
    }

    for cond in &filter.must_not {
        must_not.push(to_qdrant_cond(&cond.field, &cond.condition_type));
    }

    QdrantFilter {
        must,
        should,
        must_not,
        min_should: None,
    }
}

fn to_qdrant_cond(field: &str, ct: &ConditionType) -> Condition {
    match ct {
        ConditionType::Eq(v) | ConditionType::Ne(v) => build_match_cond(field, v),
        ConditionType::Gt(v) => {
            let n = v.as_f64().unwrap_or(0.0);
            Condition::range(
                field,
                Range {
                    gt: Some(n),
                    gte: None,
                    lt: None,
                    lte: None,
                },
            )
        }
        ConditionType::Gte(v) => {
            let n = v.as_f64().unwrap_or(0.0);
            Condition::range(
                field,
                Range {
                    gt: None,
                    gte: Some(n),
                    lt: None,
                    lte: None,
                },
            )
        }
        ConditionType::Lt(v) => {
            let n = v.as_f64().unwrap_or(0.0);
            Condition::range(
                field,
                Range {
                    gt: None,
                    gte: None,
                    lt: Some(n),
                    lte: None,
                },
            )
        }
        ConditionType::Lte(v) => {
            let n = v.as_f64().unwrap_or(0.0);
            Condition::range(
                field,
                Range {
                    gt: None,
                    gte: None,
                    lt: None,
                    lte: Some(n),
                },
            )
        }
        ConditionType::In(vs) | ConditionType::NotIn(vs) => build_in_cond(field, vs),
    }
}

fn build_match_cond(field: &str, value: &serde_json::Value) -> Condition {
    match value {
        serde_json::Value::String(s) => Condition::matches(field, s.clone()),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Condition::matches(field, i)
            } else {
                Condition::matches(field, n.to_string())
            }
        }
        serde_json::Value::Bool(b) => Condition::matches(field, *b),
        _ => Condition::matches(field, value.to_string()),
    }
}

fn build_in_cond(field: &str, values: &[serde_json::Value]) -> Condition {
    let all_ints = values.iter().all(|v| v.as_i64().is_some());
    if all_ints {
        let ints: Vec<i64> = values.iter().filter_map(|v| v.as_i64()).collect();
        Condition::matches(field, ints)
    } else {
        let strings: Vec<String> = values
            .iter()
            .map(|v| match v {
                serde_json::Value::String(s) => s.clone(),
                _ => v.to_string().trim_matches('"').to_string(),
            })
            .collect();
        Condition::matches(field, strings)
    }
}
