use atlas_core::{cosine, top_k, Doc};

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "expected {expected}, got {actual}"
    );
}

fn doc(text: &str, vector: Vec<f32>) -> Doc {
    Doc {
        text: text.to_string(),
        vector,
    }
}

#[test]
fn cosine_measures_direction_not_magnitude() {
    approx(cosine(&[1.0, 0.0], &[2.0, 0.0]), 1.0);
    approx(cosine(&[1.0, 0.0], &[0.0, 3.0]), 0.0);
    approx(cosine(&[1.0, 0.0], &[-4.0, 0.0]), -1.0);
    approx(cosine(&[1.0, 2.0], &[1.0, 2.0]), 1.0);
}

#[test]
fn cosine_degrades_to_zero_for_zero_or_mismatched_vectors() {
    approx(cosine(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
    approx(cosine(&[], &[]), 0.0);
    approx(cosine(&[1.0, 0.0], &[1.0]), 0.0);
}

#[test]
fn top_k_orders_by_similarity_and_respects_k() {
    let query = [1.0, 0.0];
    let docs = [
        doc("ortogonal", vec![0.0, 1.0]),
        doc("cercano", vec![1.0, 0.1]),
        doc("opuesto", vec![-1.0, 0.0]),
    ];

    let ranked = top_k(&query, &docs, 2);
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].0, 1);
    assert_eq!(ranked[1].0, 0);
    assert!(ranked[0].1 > ranked[1].1);
    assert_eq!(ranked[1].1, cosine(&query, &docs[0].vector));
}

#[test]
fn top_k_is_deterministic_on_ties_and_handles_edges() {
    let query = [1.0, 0.0];
    let docs = [doc("a", vec![1.0, 0.0]), doc("b", vec![1.0, 0.0])];

    let ranked = top_k(&query, &docs, 5);
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].0, 0);
    assert_eq!(ranked[1].0, 1);
    approx(ranked[0].1, ranked[1].1);

    assert!(top_k(&query, &docs, 0).is_empty());
    assert!(top_k(&query, &[], 3).is_empty());
}
