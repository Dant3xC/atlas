use atlas_datasets::{
    exercise_synonyms, food_synonyms, normalize_exercises, normalize_foods, write_exercise_db,
    write_nutrition_db,
};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "atlas-datasets-{label}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const FOOD_CSV: &str = r#""fdc_id","data_type","description","food_category_id","publication_date"
"100","foundation_food","Rice, white, long grain, unenriched, raw","","2024-01-01"
"101","foundation_food","Egg, whole, raw, frozen, pasteurized","","2024-01-01"
"102","sample_food","Ignored sample food","","2024-01-01"
"103","foundation_food","Incomplete food without energy","","2024-01-01"
"#;

const NUTRIENT_CSV: &str = r#""id","fdc_id","nutrient_id","amount","data_points","derivation_id","min","max","median","footnote","min_year_acquired"
"1","100","1008","365.0","1","1","","","","",""
"2","100","1003","7.1","1","1","","","","",""
"3","100","1004","0.66","1","1","","","","",""
"4","100","1005","80.0","1","1","","","","",""
"5","101","2047","148","1","1","","","","",""
"6","101","1003","12.4","1","1","","","","",""
"7","101","1004","9.96","1","1","","","","",""
"8","101","1005","0.96","1","1","","","","",""
"9","102","1008","100","1","1","","","","",""
"10","103","1003","1.0","1","1","","","","",""
"#;

const EXERCISES_JSON: &str = r#"[
  {
    "id": "Running_Outdoor",
    "name": "Running, Outdoor",
    "level": "beginner",
    "equipment": "body only",
    "primaryMuscles": ["quadriceps", "calves"],
    "secondaryMuscles": ["hamstrings"],
    "category": "cardio"
  },
  {
    "id": "Bodyweight_Squat",
    "name": "Bodyweight Squat",
    "level": "beginner",
    "equipment": "body only",
    "primaryMuscles": ["quadriceps"],
    "secondaryMuscles": [],
    "category": "strength"
  }
]"#;

#[test]
fn normalizes_foundation_foods_from_tiny_usda_fixture() {
    let foods = normalize_foods(FOOD_CSV, NUTRIENT_CSV).unwrap();
    assert_eq!(foods.len(), 2);
    let rice = foods.iter().find(|f| f.fdc_id == "100").unwrap();
    assert_eq!(rice.name, "Rice, white, long grain, unenriched, raw");
    assert_eq!(rice.kcal, 365.0);
    assert_eq!(rice.protein, 7.1);
    assert_eq!(rice.carbs, 80.0);
    assert_eq!(rice.fat, 0.66);
    let egg = foods.iter().find(|f| f.fdc_id == "101").unwrap();
    assert_eq!(egg.kcal, 148.0);
    assert!(!foods.iter().any(|f| f.fdc_id == "102" || f.fdc_id == "103"));
}

#[test]
fn normalizes_exercises_from_tiny_json_fixture() {
    let exercises = normalize_exercises(EXERCISES_JSON).unwrap();
    assert_eq!(exercises.len(), 2);
    let run = exercises
        .iter()
        .find(|e| e.name == "Running, Outdoor")
        .unwrap();
    assert_eq!(run.category, "cardio");
    assert_eq!(run.primary_muscles, "quadriceps, calves");
    assert!(run.met > 5.0, "running MET: {}", run.met);
    let squat = exercises
        .iter()
        .find(|e| e.name == "Bodyweight Squat")
        .unwrap();
    assert!(squat.met > 2.0 && squat.met < 8.0);
}

#[test]
fn writes_nutrition_sqlite_with_provenance_and_synonyms() {
    let dir = temp_dir("nutrition");
    let path = dir.join("nutrition.sqlite");
    let foods = normalize_foods(FOOD_CSV, NUTRIENT_CSV).unwrap();
    write_nutrition_db(&path, &foods, food_synonyms()).unwrap();

    let conn = rusqlite::Connection::open(&path).unwrap();
    let source: String = conn
        .query_row("SELECT value FROM metadata WHERE key = 'source'", [], |r| r.get(0))
        .unwrap();
    let license: String = conn
        .query_row("SELECT value FROM metadata WHERE key = 'license'", [], |r| r.get(0))
        .unwrap();
    assert!(source.contains("USDA FoodData Central"), "{source}");
    assert!(license.to_lowercase().contains("public domain"), "{license}");

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM foods", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);

    let rice: String = conn
        .query_row(
            "SELECT name FROM foods WHERE fdc_id = '100'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rice, "Rice, white, long grain, unenriched, raw");

    let synonym_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM synonyms", [], |r| r.get(0))
        .unwrap();
    assert_eq!(synonym_count as usize, food_synonyms().len());
    let rice_target: String = conn
        .query_row(
            "SELECT target FROM synonyms WHERE term = 'arroz'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(rice_target.contains("rice"), "{rice_target}");

    drop(conn);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn writes_exercise_sqlite_with_provenance_and_synonyms() {
    let dir = temp_dir("exercise");
    let path = dir.join("exercise.sqlite");
    let exercises = normalize_exercises(EXERCISES_JSON).unwrap();
    write_exercise_db(&path, &exercises, exercise_synonyms()).unwrap();

    let conn = rusqlite::Connection::open(&path).unwrap();
    let source: String = conn
        .query_row("SELECT value FROM metadata WHERE key = 'source'", [], |r| r.get(0))
        .unwrap();
    let license: String = conn
        .query_row("SELECT value FROM metadata WHERE key = 'license'", [], |r| r.get(0))
        .unwrap();
    assert!(source.contains("free-exercise-db"), "{source}");
    assert!(license.to_lowercase().contains("public domain"), "{license}");

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM exercises", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);

    let synonym_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM synonyms", [], |r| r.get(0))
        .unwrap();
    assert_eq!(synonym_count as usize, exercise_synonyms().len());

    drop(conn);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn spanish_synonyms_cover_everyday_nutrition_and_exercise_terms() {
    let food_terms: Vec<&str> = food_synonyms().iter().map(|(term, _)| *term).collect();
    for term in ["arroz", "pollo", "manzana", "huevo", "pan", "leche"] {
        assert!(food_terms.contains(&term), "falta sinónimo de alimento: {term}");
    }
    let exercise_terms: Vec<&str> = exercise_synonyms().iter().map(|(term, _)| *term).collect();
    for term in ["correr", "caminar", "sentadillas", "flexiones", "bicicleta"] {
        assert!(exercise_terms.contains(&term), "falta sinónimo de ejercicio: {term}");
    }
    assert!(food_synonyms()
        .iter()
        .all(|(_, target)| !target.trim().is_empty()));
    assert!(exercise_synonyms()
        .iter()
        .all(|(_, target)| !target.trim().is_empty()));
}
