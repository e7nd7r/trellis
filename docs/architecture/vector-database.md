# Vector Database Engine

## Overview

The vector database engine provides a flexible abstraction layer for storing and querying vector embeddings with metadata. It supports multiple backends through a trait-based architecture, currently implemented with SQLite-vec and designed for easy extension to Qdrant or other vector databases.

## Key Concepts

### Collections
A **collection** is a named group of vectors with consistent properties:
- Fixed dimensionality (e.g., 384 for embeddings)
- Single distance metric (Cosine, Euclidean, or Dot product)
- Independent storage and indexing

Example: A "books" collection might store 384-dimensional embeddings of book descriptions.

### Points
A **point** is the fundamental unit of data:
```rust
pub struct Point {
    pub id: String,              // Unique identifier
    pub vector: Vec<f32>,        // Embedding vector
    pub payload: Option<Payload> // JSON metadata
}
```

### Payloads
**Payloads** are JSON objects attached to points for filtering and metadata:
```rust
// Example payload
{
    "title": "The Great Gatsby",
    "author": "F. Scott Fitzgerald",
    "year": 1925,
    "genre": "Fiction"
}
```

### Distance Metrics

**Cosine Distance** (most common for embeddings):
- Range: [0, 2]
- Best for: Normalized vectors, semantic similarity
- Use when: Direction matters more than magnitude

**Euclidean Distance** (L2 norm):
- Range: [0, ∞)
- Best for: Spatial data, when magnitude matters
- Use when: Absolute distance is important

**Dot Product**:
- Range: [-∞, ∞]
- Best for: Unnormalized vectors
- Use when: Both direction and magnitude matter

## Architecture

### Core Trait: VectorDB

All backends implement this trait (`src/vectordb/mod.rs`):

```rust
pub trait VectorDB {
    // Initialization
    fn new(path: &str) -> Result<Self>;

    // Collection management
    fn create_collection(&mut self, name: &str, dimension: usize, distance: Distance) -> Result<()>;
    fn delete_collection(&mut self, name: &str) -> Result<bool>;
    fn list_collections(&self) -> Result<Vec<String>>;
    fn collection_exists(&self, name: &str) -> Result<bool>;
    fn collection_info(&self, name: &str) -> Result<Option<CollectionInfo>>;

    // Point operations
    fn upsert_point(&mut self, collection: &str, point: Point) -> Result<()>;
    fn upsert_points(&mut self, collection: &str, points: Vec<Point>) -> Result<()>;
    fn get_point(&self, collection: &str, id: &str) -> Result<Option<Point>>;
    fn delete_point(&mut self, collection: &str, id: &str) -> Result<bool>;
    fn count_points(&self, collection: &str) -> Result<usize>;
    fn clear_collection(&mut self, collection: &str) -> Result<()>;

    // Search
    fn search(&self, collection: &str, query: &Query) -> Result<Vec<SearchResult>>;
}
```

### Type System

#### Query
Represents a search request:
```rust
pub struct Query {
    pub vector: Vec<f32>,           // Query vector
    pub limit: usize,                // Max results
    pub filter: Option<Filter>,      // Metadata filters
    pub score_threshold: Option<f32> // Min similarity [0, 1]
}

// Builder pattern
let query = Query::new(embedding, 10)
    .with_filter(filter)
    .with_score_threshold(0.8);
```

#### Filter
Boolean logic for payload filtering:
```rust
pub struct Filter {
    pub must: Vec<FilterCondition>,      // AND - all must match
    pub should: Vec<FilterCondition>,    // OR - at least one matches
    pub must_not: Vec<FilterCondition>   // NOT - none must match
}

pub enum ConditionType {
    Eq(Value),                           // field = value
    Ne(Value),                           // field != value
    Gt(Value), Gte(Value),              // field > value, >=
    Lt(Value), Lte(Value),              // field < value, <=
    In(Vec<Value>),                     // field IN (...)
    NotIn(Vec<Value>),                  // field NOT IN (...)
}

// Example: Books from 1920-1930 by Fitzgerald or Hemingway
let filter = Filter::new()
    .must(FilterCondition::new("year", ConditionType::Gte(json!(1920))))
    .must(FilterCondition::new("year", ConditionType::Lte(json!(1930))))
    .should(FilterCondition::new("author", ConditionType::Eq(json!("F. Scott Fitzgerald"))))
    .should(FilterCondition::new("author", ConditionType::Eq(json!("Ernest Hemingway"))));
```

#### SearchResult
Search results with similarity scores:
```rust
pub struct SearchResult {
    pub point: Point,   // The matching point
    pub score: f32      // Similarity [0, 1], higher is better
}
```

### Generic Collection Handle

Type-safe wrapper for any backend:
```rust
pub struct Collection<B: VectorDB> {
    backend: B,
    name: String,
}

// Usage is backend-agnostic
let mut collection = Collection::new(backend, "books".to_string());
collection.create(384, Distance::Cosine)?;
collection.upsert_point(point)?;
let results = collection.search(&query)?;
```

## SQLite Backend

Location: `src/vectordb/sqlite.rs`

### Storage Model

Each collection uses **two tables**:

1. **Vector Table** (`{collection}_vectors`):
   - Virtual table using sqlite-vec's `vec0`
   - Stores: `id TEXT PRIMARY KEY`, `embedding float[dimension]`
   - Provides distance calculation functions

2. **Payload Table** (`{collection}_payload`):
   - Regular SQLite table
   - Stores: `id TEXT PRIMARY KEY`, `payload TEXT` (JSON)
   - Enables rich metadata queries

3. **Metadata Table** (`__collections`):
   - Tracks all collections
   - Stores: `name`, `dimension`, `distance`

### Example Schema

For a collection "books" with dimension 384:
```sql
-- Vector storage (sqlite-vec virtual table)
CREATE VIRTUAL TABLE books_vectors USING vec0(
    id TEXT PRIMARY KEY,
    embedding float[384]
);

-- Payload storage
CREATE TABLE books_payload (
    id TEXT PRIMARY KEY,
    payload TEXT
);

-- Collection metadata
INSERT INTO __collections (name, dimension, distance)
VALUES ('books', 384, 'cosine');
```

### Vector Encoding

Vectors are stored as raw float32 bytes:
```rust
// Encoding: Vec<f32> -> Vec<u8>
fn vector_to_bytes(vector: &[f32]) -> Vec<u8> {
    vector.iter()
        .flat_map(|&f| f.to_le_bytes())
        .collect()
}

// Decoding: Vec<u8> -> Vec<f32>
fn bytes_to_vector(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}
```

### Distance Functions

SQLite-vec provides built-in functions:
- `vec_distance_cosine(v1, v2)` → [0, 2]
- `vec_distance_L2(v1, v2)` → [0, ∞)
- `vec_distance_dot(v1, v2)` → distance

Converted to normalized scores [0, 1]:
```rust
fn distance_to_score(distance: f32, metric: Distance) -> f32 {
    match metric {
        Distance::Cosine => 1.0 - (distance / 2.0).clamp(0.0, 1.0),
        Distance::Euclidean => 1.0 / (1.0 + distance),
        Distance::Dot => 1.0 - (distance / 2.0).clamp(0.0, 1.0),
    }
}
```

### Filter Implementation

Filters use SQLite's JSON functions:

```sql
-- Example: city = "Berlin" AND price > 15
SELECT v.id, v.embedding, p.payload, vec_distance_cosine(v.embedding, ?1) as distance
FROM books_vectors v
LEFT JOIN books_payload p ON v.id = p.id
WHERE json_extract(p.payload, '$.city') = ?3
  AND CAST(json_extract(p.payload, '$.price') AS REAL) > ?4
ORDER BY distance ASC
LIMIT ?2
```

Filter generation:
```rust
fn build_filter_clause(filter: &Filter, param_offset: usize)
    -> (String, Vec<serde_json::Value>)
{
    // Converts Filter to WHERE clause with numbered placeholders
    // Returns (SQL clause, parameter values)
}
```

### Initialization

SQLite-vec is loaded as an auto-extension:
```rust
unsafe {
    sqlite3_auto_extension(Some(std::mem::transmute(
        sqlite_vec::sqlite3_vec_init as *const (),
    )));
}
let conn = Connection::open(path)?;
```

## Usage Examples

### Basic Operations

```rust
use vectordb::{SqliteBackend, VectorDB, Point, Query, Distance};

// Create backend
let mut db = SqliteBackend::new("vectors.db")?;

// Create collection
db.create_collection("books", 384, Distance::Cosine)?;

// Insert points
let point = Point::with_payload(
    "gatsby",
    vec![0.1; 384],
    json!({
        "title": "The Great Gatsby",
        "author": "F. Scott Fitzgerald",
        "year": 1925
    })
);
db.upsert_point("books", point)?;

// Search
let query = Query::new(vec![0.1; 384], 10);
let results = db.search("books", &query)?;

for result in results {
    println!("{}: {:.4}", result.point.id, result.score);
}
```

### Using Generic Collection

```rust
use vectordb::{Collection, SqliteBackend, Point, Query, Distance};

// Type-safe collection handle
let backend = SqliteBackend::new(":memory:")?;
let mut collection = Collection::new(backend, "books".to_string());

// Create and configure
collection.create(384, Distance::Cosine)?;

// Work with collection
collection.upsert_point(Point::new("id1", vec![0.1; 384]))?;
let results = collection.search(&Query::new(vec![0.1; 384], 5))?;
```

### Advanced Filtering

```rust
use vectordb::{Filter, FilterCondition, ConditionType, Query};
use serde_json::json;

// Complex filter: Fiction books from 1920s, excluding romance
let filter = Filter::new()
    // Must be fiction
    .must(FilterCondition::new("genre", ConditionType::Eq(json!("Fiction"))))
    // Must be from 1920-1929
    .must(FilterCondition::new("year", ConditionType::Gte(json!(1920))))
    .must(FilterCondition::new("year", ConditionType::Lt(json!(1930))))
    // Must not be romance
    .must_not(FilterCondition::new("subgenre", ConditionType::Eq(json!("Romance"))));

let query = Query::new(embedding, 10)
    .with_filter(filter)
    .with_score_threshold(0.75);

let results = db.search("books", &query)?;
```

### Batch Operations

```rust
// Batch insert
let points = vec![
    Point::with_payload("id1", vec![0.1; 384], json!({"title": "Book 1"})),
    Point::with_payload("id2", vec![0.2; 384], json!({"title": "Book 2"})),
    Point::with_payload("id3", vec![0.3; 384], json!({"title": "Book 3"})),
];

db.upsert_points("books", points)?;

// Get collection info
let info = db.collection_info("books")?.unwrap();
println!("Collection: {}", info.name);
println!("Dimension: {}", info.dimension);
println!("Points: {}", info.points_count);
```

## Adding a New Backend

### Step 1: Create Module File

Create `src/vectordb/qdrant.rs`:

```rust
use color_eyre::Result;
use qdrant_client::Qdrant;
use qdrant_client::qdrant::{
    CreateCollectionBuilder, VectorParamsBuilder, Distance as QdrantDistance,
    PointStruct, UpsertPointsBuilder, SearchPoints,
};

use super::types::{Distance, Point, Query, SearchResult};
use super::{CollectionInfo, VectorDB};

pub struct QdrantBackend {
    client: Qdrant,
}
```

### Step 2: Implement VectorDB Trait

```rust
impl VectorDB for QdrantBackend {
    fn new(url: &str) -> Result<Self> {
        let client = Qdrant::from_url(url).build()?;
        Ok(Self { client })
    }

    fn create_collection(&mut self, name: &str, dimension: usize, distance: Distance)
        -> Result<()>
    {
        let qdrant_distance = match distance {
            Distance::Cosine => QdrantDistance::Cosine,
            Distance::Euclidean => QdrantDistance::Euclid,
            Distance::Dot => QdrantDistance::Dot,
        };

        self.client.create_collection(
            CreateCollectionBuilder::new(name)
                .vectors_config(VectorParamsBuilder::new(dimension, qdrant_distance))
        ).await?;

        Ok(())
    }

    fn upsert_point(&mut self, collection: &str, point: Point) -> Result<()> {
        let qdrant_point = to_qdrant_point(point);

        self.client.upsert_points(
            UpsertPointsBuilder::new(collection, vec![qdrant_point])
                .wait(true)
        ).await?;

        Ok(())
    }

    fn search(&self, collection: &str, query: &Query) -> Result<Vec<SearchResult>> {
        let search_points = SearchPoints {
            collection_name: collection.to_string(),
            vector: query.vector.clone(),
            limit: query.limit as u64,
            with_payload: Some(true.into()),
            score_threshold: query.score_threshold,
            filter: query.filter.as_ref().map(to_qdrant_filter),
            ..Default::default()
        };

        let results = self.client.search_points(search_points).await?;

        Ok(results.result.into_iter()
            .map(from_qdrant_result)
            .collect())
    }

    // Implement remaining methods...
}
```

### Step 3: Add Type Converters

```rust
fn to_qdrant_point(point: Point) -> PointStruct {
    let payload = point.payload
        .map(|p| qdrant_client::Payload::try_from(p).unwrap())
        .unwrap_or_default();

    PointStruct::new(point.id, point.vector, payload)
}

fn from_qdrant_result(result: ScoredPoint) -> SearchResult {
    SearchResult {
        point: Point {
            id: result.id.to_string(),
            vector: result.vectors.unwrap().into_iter().next().unwrap().data,
            payload: Some(result.payload.into()),
        },
        score: result.score,
    }
}

fn to_qdrant_filter(filter: &Filter) -> qdrant_client::qdrant::Filter {
    // Map our Filter to Qdrant's Filter format
    // Convert must/should/must_not to Qdrant Conditions
    todo!()
}
```

### Step 4: Register Backend

In `src/vectordb/mod.rs`:
```rust
mod sqlite;
mod qdrant;
mod types;

pub use sqlite::SqliteBackend;
pub use qdrant::QdrantBackend;
```

### Step 5: Add Dependencies

In `Cargo.toml`:
```toml
[dependencies]
qdrant-client = { version = "1.11", features = ["serde"] }
```

### Step 6: Add Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_qdrant_create_collection() {
        let mut backend = QdrantBackend::new("http://localhost:6334").unwrap();
        backend.create_collection("test", 128, Distance::Cosine).unwrap();

        assert!(backend.collection_exists("test").unwrap());
    }

    #[tokio::test]
    async fn test_qdrant_search_with_filters() {
        // Test implementation
    }
}
```

### Step 7: Usage

```rust
// Users can now choose backends transparently
use vectordb::{QdrantBackend, Collection, VectorDB, Point, Query, Distance};

let backend = QdrantBackend::new("http://localhost:6334")?;
let mut collection = Collection::new(backend, "books".to_string());

// Same API as SQLite!
collection.create(384, Distance::Cosine)?;
collection.upsert_point(Point::new("1", vec![0.1; 384]))?;
let results = collection.search(&Query::new(vec![0.1; 384], 10))?;
```

## Backend Comparison

| Feature | SQLite-vec | Qdrant |
|---------|-----------|--------|
| **Type** | Embedded library | Client-server |
| **Storage** | File or in-memory | Distributed storage |
| **Deployment** | Bundled with app | Separate service |
| **Scalability** | Single machine | Horizontal scaling |
| **Setup** | Zero configuration | Requires server |
| **Performance** | Fast for small datasets | Optimized for scale |
| **Dependencies** | rusqlite, sqlite-vec | qdrant-client |
| **Best For** | Development, prototypes | Production, large scale |
| **Persistence** | SQLite file | Persistent storage |
| **Filtering** | SQL + JSON functions | Native filter DSL |
| **Distance Metrics** | Cosine, L2, Dot | Cosine, Euclid, Dot, Manhattan |

## Testing

### Run All Tests
```bash
cargo test vectordb
```

### Run Backend-Specific Tests
```bash
cargo test vectordb::sqlite
cargo test vectordb::types
```

### Test Coverage
Current test coverage:
- **20 vectordb tests** (all passing)
- **10 SQLite backend tests**
- **6 filter tests**
- **4 type tests**

Example test:
```rust
#[test]
fn test_filter_with_complex_conditions() {
    let mut backend = SqliteBackend::new(":memory:").unwrap();
    backend.create_collection("test", 3, Distance::Cosine).unwrap();

    // Insert test data
    backend.upsert_point("test",
        Point::with_payload("1", vec![1.0, 0.0, 0.0],
            json!({"city": "Berlin", "price": 10.0}))
    ).unwrap();

    // Test complex filter
    let filter = Filter::new()
        .must(FilterCondition::new("city", ConditionType::Eq(json!("Berlin"))))
        .must(FilterCondition::new("price", ConditionType::Gt(json!(5.0))));

    let query = Query::new(vec![1.0, 0.0, 0.0], 10).with_filter(filter);
    let results = backend.search("test", &query).unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].point.id, "1");
}
```

## Performance Considerations

### SQLite Backend

**Indexing**: sqlite-vec automatically indexes vectors
- Fast insertion for collections < 1M points
- Approximate nearest neighbor search

**Memory Usage**:
- `:memory:` for temporary data
- File-based for persistence
- ~4 bytes per dimension per point

**Optimization Tips**:
- Batch inserts with `upsert_points()`
- Use appropriate `limit` in queries
- Index payload fields if filtering heavily
- Consider VACUUM for file-based storage

### General Best Practices

1. **Normalize vectors** before storage if using Cosine distance
2. **Batch operations** when inserting many points
3. **Use score thresholds** to limit low-quality results
4. **Cache collection info** if accessing frequently
5. **Monitor dimension sizes** (384, 768, 1536 are common)

## References

### SQLite-vec
- **Repository**: https://github.com/asg017/sqlite-vec
- **Documentation**: https://alexgarcia.xyz/sqlite-vec/
- **Rust Example**: https://github.com/asg017/sqlite-vec/blob/main/examples/simple-rust/demo.rs

### Qdrant
- **Website**: https://qdrant.tech/
- **Documentation**: https://qdrant.tech/documentation/
- **Rust Client**: https://docs.rs/qdrant-client/
- **Concepts**: https://qdrant.tech/documentation/concepts/

### Vector Embeddings
- **Sentence Transformers**: Popular embedding models
- **OpenAI Embeddings**: High-quality commercial embeddings
- **Hugging Face**: Open-source embedding models

## Troubleshooting

### SQLite-vec not loading
```rust
// Ensure auto_extension is called before opening connection
unsafe {
    sqlite3_auto_extension(Some(std::mem::transmute(
        sqlite_vec::sqlite3_vec_init as *const (),
    )));
}
```

### Dimension mismatch errors
```
Error: Vector dimension 512 does not match collection dimension 384
```
Ensure query vectors match collection dimension.

### Filter not working
- Check JSON payload structure
- Verify field names match exactly
- Use correct ConditionType for data type

### Low search scores
- Normalize vectors if using Cosine distance
- Check if embeddings are from same model
- Verify distance metric is appropriate

---

**Module**: `src/vectordb/`
**Version**: 0.1.0
**Status**: Production-ready (SQLite backend)
**Last Updated**: 2025-11-29
