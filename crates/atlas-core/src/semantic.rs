//! Deterministic semantic ranking built from pure math.
//!
//! The embedding model lives outside this crate; cosine similarity and top-k
//! ordering are plain functions so ranking stays offline and testable (S2).

/// A stored text and the embedding vector that represents it.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub text: String,
    pub vector: Vec<f32>,
}

/// Cosine similarity between two vectors.
///
/// Returns `0.0` when the vectors are empty, have different lengths, or either
/// has zero magnitude, so malformed embeddings cannot panic or produce NaN.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    let score = dot / (norm_a.sqrt() * norm_b.sqrt());
    score.clamp(-1.0, 1.0)
}

/// Rank documents by cosine similarity to `query`, best first.
///
/// Returns `(doc_index, score)` pairs; ties preserve the original document
/// order so ranking is deterministic. At most `k` pairs are returned.
pub fn top_k(query: &[f32], docs: &[Doc], k: usize) -> Vec<(usize, f32)> {
    let mut scored: Vec<(usize, f32)> = docs
        .iter()
        .enumerate()
        .map(|(index, doc)| (index, cosine(query, &doc.vector)))
        .collect();
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    scored.truncate(k);
    scored
}
