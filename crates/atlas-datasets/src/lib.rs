//! Fetch, normalize and package the offline nutrition and exercise datasets.
//!
//! The packaged SQLite files record their source and licence in `metadata`,
//! carry a small Spanish synonym table and stay small enough to ship with the
//! app (S1, S2, S3, S5).

use rusqlite::params;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

pub const NUTRITION_SOURCE: &str = "USDA FoodData Central Foundation Foods (2025-04-24)";
pub const NUTRITION_SOURCE_URL: &str =
    "https://fdc.nal.usda.gov/fdc-datasets/FoodData_Central_foundation_food_csv_2025-04-24.zip";
pub const NUTRITION_LICENSE: &str = "Public domain (CC0 1.0)";

pub const EXERCISE_SOURCE: &str = "free-exercise-db (yuhonas/free-exercise-db)";
pub const EXERCISE_SOURCE_URL: &str =
    "https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/dist/exercises.json";
pub const EXERCISE_LICENSE: &str = "Public domain (Unlicense)";

#[derive(Clone, Debug, PartialEq)]
pub struct FoodRecord {
    pub fdc_id: String,
    pub name: String,
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExerciseRecord {
    pub id: String,
    pub name: String,
    pub category: String,
    pub level: String,
    pub equipment: String,
    pub primary_muscles: String,
    pub met: f64,
}

/// Spanish everyday food terms mapped to English dataset search terms.
pub fn food_synonyms() -> &'static [(&'static str, &'static str)] {
    &[
        ("arroz", "rice white long grain"),
        ("arroz blanco", "rice white long grain"),
        ("arroz integral", "rice brown long grain"),
        ("pollo", "chicken breast"),
        ("pechuga", "chicken breast"),
        ("pechuga de pollo", "chicken breast"),
        ("manzana", "apple red delicious"),
        ("manzana roja", "apple red delicious"),
        ("manzana verde", "apple granny smith"),
        ("huevo", "egg whole raw"),
        ("huevos", "egg whole raw"),
        ("pan", "bread white commercially"),
        ("pan blanco", "bread white commercially"),
        ("pan integral", "bread whole wheat commercially"),
        ("leche", "milk whole"),
        ("banana", "bananas ripe raw"),
        ("platano", "bananas ripe raw"),
        ("plátano", "bananas ripe raw"),
        ("lentejas", "lentils dry"),
        ("yogur", "yogurt plain whole milk"),
        ("yogurt", "yogurt plain whole milk"),
        ("avena", "oats rolled"),
        ("papa", "potatoes russet raw"),
        ("patata", "potatoes russet raw"),
        ("tomate", "tomato roma"),
        ("carne", "beef"),
        ("carne de vaca", "beef"),
        ("queso", "cheese cheddar"),
    ]
}

/// Spanish everyday exercise terms mapped to English dataset search terms.
pub fn exercise_synonyms() -> &'static [(&'static str, &'static str)] {
    &[
        ("correr", "running outdoor"),
        ("caminar", "walking outdoor"),
        ("caminata", "walking outdoor"),
        ("bicicleta", "bicycling"),
        ("bici", "bicycling"),
        ("ciclismo", "bicycling"),
        ("natacion", "swimming freestyle"),
        ("natación", "swimming freestyle"),
        ("nadar", "swimming freestyle"),
        ("sentadillas", "bodyweight squat"),
        ("sentadilla", "bodyweight squat"),
        ("flexiones", "push-up"),
        ("lagartijas", "push-up"),
        ("abdominales", "crunch"),
        ("dominadas", "pull-up"),
        ("plancha", "plank"),
        ("pesas", "barbell bench press"),
        ("gimnasio", "barbell bench press"),
        ("saltar la cuerda", "rope jumping"),
        ("estirar", "stretch"),
        ("boxeo", "shadow boxing"),
        ("senderismo", "hiking"),
        ("remo", "rowing stationary"),
        ("eliptica", "elliptical trainer"),
        ("elíptica", "elliptical trainer"),
    ]
}

/// Parse a small RFC 4180-style CSV into rows of fields.
fn parse_csv(input: &str) -> Vec<Vec<String>> {
    let input = input.trim_start_matches('\u{feff}');
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            match ch {
                '"' => {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        field.push('"');
                    } else {
                        in_quotes = false;
                    }
                }
                other => field.push(other),
            }
        } else {
            match ch {
                '"' => in_quotes = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                other => field.push(other),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn header_index(header: &[String], name: &str) -> Option<usize> {
    header
        .iter()
        .position(|column| column.trim().eq_ignore_ascii_case(name))
}

fn parse_amount(raw: &str) -> Option<f64> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    raw.parse::<f64>().ok().filter(|value| value.is_finite())
}

#[derive(Default)]
struct Nutrients {
    energy_1008: Option<f64>,
    energy_2047: Option<f64>,
    energy_2048: Option<f64>,
    protein: Option<f64>,
    fat: Option<f64>,
    carbs: Option<f64>,
}

/// Normalize USDA FoodData Central foundation CSV files into rows with values
/// per 100 g. Foods without complete energy and macro values are skipped.
pub fn normalize_foods(food_csv: &str, nutrient_csv: &str) -> Result<Vec<FoodRecord>, String> {
    let food_rows = parse_csv(food_csv);
    let header = food_rows
        .first()
        .ok_or_else(|| "food.csv está vacío".to_string())?;
    let id_idx = header_index(header, "fdc_id")
        .ok_or_else(|| "food.csv no tiene la columna fdc_id".to_string())?;
    let type_idx = header_index(header, "data_type")
        .ok_or_else(|| "food.csv no tiene la columna data_type".to_string())?;
    let desc_idx = header_index(header, "description")
        .ok_or_else(|| "food.csv no tiene la columna description".to_string())?;
    let food_width = id_idx.max(type_idx).max(desc_idx) + 1;

    let mut foundation: HashMap<String, String> = HashMap::new();
    for row in food_rows.iter().skip(1) {
        if row.len() < food_width {
            continue;
        }
        if row[type_idx].trim() != "foundation_food" {
            continue;
        }
        let id = row[id_idx].trim();
        let description = row[desc_idx].trim();
        if id.is_empty() || description.is_empty() {
            continue;
        }
        foundation.insert(id.to_string(), description.to_string());
    }

    let nutrient_rows = parse_csv(nutrient_csv);
    let header = nutrient_rows
        .first()
        .ok_or_else(|| "food_nutrient.csv está vacío".to_string())?;
    let fdc_idx = header_index(header, "fdc_id")
        .ok_or_else(|| "food_nutrient.csv no tiene la columna fdc_id".to_string())?;
    let nutrient_id_idx = header_index(header, "nutrient_id")
        .ok_or_else(|| "food_nutrient.csv no tiene la columna nutrient_id".to_string())?;
    let amount_idx = header_index(header, "amount")
        .ok_or_else(|| "food_nutrient.csv no tiene la columna amount".to_string())?;
    let nutrient_width = fdc_idx.max(nutrient_id_idx).max(amount_idx) + 1;

    let mut nutrients: HashMap<String, Nutrients> = HashMap::new();
    for row in nutrient_rows.iter().skip(1) {
        if row.len() < nutrient_width {
            continue;
        }
        let fdc_id = row[fdc_idx].trim();
        if !foundation.contains_key(fdc_id) {
            continue;
        }
        let Some(amount) = parse_amount(&row[amount_idx]) else {
            continue;
        };
        let entry = nutrients.entry(fdc_id.to_string()).or_default();
        match row[nutrient_id_idx].trim() {
            "1008" => entry.energy_1008 = Some(amount),
            "2047" => entry.energy_2047 = Some(amount),
            "2048" => entry.energy_2048 = Some(amount),
            "1003" => entry.protein = Some(amount),
            "1004" => entry.fat = Some(amount),
            "1005" => entry.carbs = Some(amount),
            _ => {}
        }
    }

    let mut by_name: BTreeMap<String, FoodRecord> = BTreeMap::new();
    for (fdc_id, name) in foundation {
        let Some(values) = nutrients.get(&fdc_id) else {
            continue;
        };
        let energy = values
            .energy_1008
            .or(values.energy_2047)
            .or(values.energy_2048);
        let (Some(kcal), Some(protein), Some(fat), Some(carbs)) =
            (energy, values.protein, values.fat, values.carbs)
        else {
            continue;
        };
        let record = FoodRecord {
            fdc_id: fdc_id.clone(),
            name: name.clone(),
            kcal,
            protein,
            carbs,
            fat,
        };
        let key = name.to_lowercase();
        let replace = match by_name.get(&key) {
            None => true,
            Some(existing) => {
                record.fdc_id.parse::<i64>().unwrap_or(i64::MAX)
                    < existing.fdc_id.parse::<i64>().unwrap_or(i64::MAX)
            }
        };
        if replace {
            by_name.insert(key, record);
        }
    }
    Ok(by_name.into_values().collect())
}

/// Map an exercise category/name to a conventional MET estimate used by the
/// calorie formula `MET * 3.5 * kg / 200 * minutes`.
fn met_for(category: &str, name: &str) -> f64 {
    if category.eq_ignore_ascii_case("cardio") {
        let lower = name.to_lowercase();
        if lower.contains("running")
            || lower.contains("jogging")
            || lower.contains("sprint")
        {
            9.8
        } else if lower.contains("bicycl") || lower.contains("bike") {
            7.5
        } else if lower.contains("swim") {
            8.0
        } else if lower.contains("walking")
            || lower.contains("hiking")
            || lower.contains("rucking")
        {
            4.3
        } else if lower.contains("rowing") {
            7.0
        } else {
            7.0
        }
    } else {
        match category.to_lowercase().as_str() {
            "plyometrics" => 8.0,
            "stretching" => 2.5,
            "powerlifting" | "olympic weightlifting" | "strongman" => 6.0,
            _ => 5.0,
        }
    }
}

/// Normalize free-exercise-db JSON into rows with a category-based MET.
pub fn normalize_exercises(json: &str) -> Result<Vec<ExerciseRecord>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("JSON de ejercicios inválido: {e}"))?;
    let items = value
        .as_array()
        .ok_or_else(|| "el JSON de ejercicios debe ser una lista".to_string())?;
    let mut records: Vec<ExerciseRecord> = Vec::new();
    for item in items {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .unwrap_or(name)
            .to_string();
        let category = item
            .get("category")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("strength")
            .to_string();
        let level = item
            .get("level")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("unknown")
            .to_string();
        let equipment = item
            .get("equipment")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("other")
            .to_string();
        let primary_muscles = item
            .get("primaryMuscles")
            .and_then(|v| v.as_array())
            .map(|muscles| {
                muscles
                    .iter()
                    .filter_map(|m| m.as_str())
                    .map(str::trim)
                    .filter(|m| !m.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let met = met_for(&category, name);
        records.push(ExerciseRecord {
            id,
            name: name.to_string(),
            category,
            level,
            equipment,
            primary_muscles,
            met,
        });
    }
    records.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    records.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    Ok(records)
}

fn prepare_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("no se pudo crear {}: {e}", parent.display()))?;
        }
    }
    Ok(())
}

fn write_metadata(
    tx: &rusqlite::Transaction<'_>,
    dataset: &str,
    source: &str,
    source_url: &str,
    license: &str,
    format: &str,
    entries: usize,
) -> Result<(), String> {
    let mut stmt = tx
        .prepare("INSERT INTO metadata (key, value) VALUES (?1, ?2)")
        .map_err(|e| e.to_string())?;
    let rows = [
        ("dataset", dataset.to_string()),
        ("source", source.to_string()),
        ("source_url", source_url.to_string()),
        ("license", license.to_string()),
        ("format", format.to_string()),
        ("entries", entries.to_string()),
    ];
    for (key, value) in rows {
        stmt.execute(params![key, value]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Write a compact nutrition SQLite file with provenance and Spanish synonyms.
pub fn write_nutrition_db(
    path: &Path,
    records: &[FoodRecord],
    synonyms: &[(&str, &str)],
) -> Result<(), String> {
    prepare_parent(path)?;
    let mut conn = rusqlite::Connection::open(path)
        .map_err(|e| format!("no se pudo abrir {}: {e}", path.display()))?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute_batch(
        "DROP TABLE IF EXISTS foods;
         DROP TABLE IF EXISTS synonyms;
         DROP TABLE IF EXISTS metadata;
         CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE foods (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             fdc_id TEXT NOT NULL,
             name TEXT NOT NULL,
             kcal REAL NOT NULL,
             protein REAL NOT NULL,
             carbs REAL NOT NULL,
             fat REAL NOT NULL
         );
         CREATE TABLE synonyms (
             term TEXT NOT NULL,
             target TEXT NOT NULL,
             PRIMARY KEY (term, target)
         );",
    )
    .map_err(|e| e.to_string())?;
    write_metadata(
        &tx,
        "nutrition",
        NUTRITION_SOURCE,
        NUTRITION_SOURCE_URL,
        NUTRITION_LICENSE,
        "USDA FoodData Central Foundation Foods CSV",
        records.len(),
    )?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO foods (fdc_id, name, kcal, protein, carbs, fat) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(|e| e.to_string())?;
        for record in records {
            stmt.execute(params![
                record.fdc_id,
                record.name,
                record.kcal,
                record.protein,
                record.carbs,
                record.fat
            ])
            .map_err(|e| e.to_string())?;
        }
        let mut synonym_stmt = tx
            .prepare("INSERT OR IGNORE INTO synonyms (term, target) VALUES (?1, ?2)")
            .map_err(|e| e.to_string())?;
        for (term, target) in synonyms {
            synonym_stmt
                .execute(params![term, target])
                .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Write a compact exercise SQLite file with provenance and Spanish synonyms.
pub fn write_exercise_db(
    path: &Path,
    records: &[ExerciseRecord],
    synonyms: &[(&str, &str)],
) -> Result<(), String> {
    prepare_parent(path)?;
    let mut conn = rusqlite::Connection::open(path)
        .map_err(|e| format!("no se pudo abrir {}: {e}", path.display()))?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute_batch(
        "DROP TABLE IF EXISTS exercises;
         DROP TABLE IF EXISTS synonyms;
         DROP TABLE IF EXISTS metadata;
         CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE exercises (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             source_id TEXT NOT NULL,
             name TEXT NOT NULL,
             category TEXT NOT NULL,
             level TEXT NOT NULL,
             equipment TEXT NOT NULL,
             primary_muscles TEXT NOT NULL,
             met REAL NOT NULL
         );
         CREATE TABLE synonyms (
             term TEXT NOT NULL,
             target TEXT NOT NULL,
             PRIMARY KEY (term, target)
         );",
    )
    .map_err(|e| e.to_string())?;
    write_metadata(
        &tx,
        "exercise",
        EXERCISE_SOURCE,
        EXERCISE_SOURCE_URL,
        EXERCISE_LICENSE,
        "free-exercise-db JSON",
        records.len(),
    )?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO exercises \
                 (source_id, name, category, level, equipment, primary_muscles, met) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .map_err(|e| e.to_string())?;
        for record in records {
            stmt.execute(params![
                record.id,
                record.name,
                record.category,
                record.level,
                record.equipment,
                record.primary_muscles,
                record.met
            ])
            .map_err(|e| e.to_string())?;
        }
        let mut synonym_stmt = tx
            .prepare("INSERT OR IGNORE INTO synonyms (term, target) VALUES (?1, ?2)")
            .map_err(|e| e.to_string())?;
        for (term, target) in synonyms {
            synonym_stmt
                .execute(params![term, target])
                .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}
