//! Fetch the public datasets, normalize them and write the packaged SQLite
//! files under `data/datasets/` (offline for every later lookup).

use atlas_datasets::{
    exercise_synonyms, food_synonyms, normalize_exercises, normalize_foods, write_exercise_db,
    write_nutrition_db, EXERCISE_SOURCE_URL, NUTRITION_SOURCE_URL,
};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    if let Err(err) = run() {
        eprintln!("atlas-datasets: {err}");
        std::process::exit(1);
    }
}

fn usage() {
    println!(
        "Uso: atlas-datasets [--out data/datasets] [--cache <dir>]\n\
         Descarga (con curl) los datasets públicos, los normaliza y escribe\n\
         nutrition.sqlite y exercise.sqlite con su fuente y licencia."
    );
}

fn run() -> Result<(), String> {
    let mut out_dir = PathBuf::from("data/datasets");
    let mut cache_dir: Option<PathBuf> = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => {
                out_dir = PathBuf::from(
                    args.next()
                        .ok_or_else(|| "--out necesita una ruta".to_string())?,
                );
            }
            "--cache" => {
                cache_dir = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| "--cache necesita una ruta".to_string())?,
                ));
            }
            "--help" | "-h" => {
                usage();
                return Ok(());
            }
            other => return Err(format!("argumento desconocido: {other}")),
        }
    }
    let cache = cache_dir.unwrap_or_else(|| env::temp_dir().join("atlas-datasets-cache"));
    fs::create_dir_all(&cache)
        .map_err(|e| format!("no se pudo crear {}: {e}", cache.display()))?;

    let exercises_path = cache.join("exercises.json");
    if !exercises_path.exists() {
        download(EXERCISE_SOURCE_URL, &exercises_path)?;
    }

    let csv_dir = cache.join("FoodData_Central_foundation_food_csv_2025-04-24");
    if !csv_dir.join("food.csv").exists() {
        let zip_path = cache.join("FoodData_Central_foundation_food_csv_2025-04-24.zip");
        if !zip_path.exists() {
            download(NUTRITION_SOURCE_URL, &zip_path)?;
        }
        extract_zip(&zip_path, &cache)?;
    }

    let food_csv = fs::read_to_string(csv_dir.join("food.csv"))
        .map_err(|e| format!("no se pudo leer food.csv: {e}"))?;
    let nutrient_csv = fs::read_to_string(csv_dir.join("food_nutrient.csv"))
        .map_err(|e| format!("no se pudo leer food_nutrient.csv: {e}"))?;
    let foods = normalize_foods(&food_csv, &nutrient_csv)?;

    let exercises_json = fs::read_to_string(&exercises_path)
        .map_err(|e| format!("no se pudo leer exercises.json: {e}"))?;
    let exercises = normalize_exercises(&exercises_json)?;

    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("no se pudo crear {}: {e}", out_dir.display()))?;
    let nutrition_path = out_dir.join("nutrition.sqlite");
    let exercise_path = out_dir.join("exercise.sqlite");
    write_nutrition_db(&nutrition_path, &foods, food_synonyms())?;
    write_exercise_db(&exercise_path, &exercises, exercise_synonyms())?;

    let nutrition_bytes = fs::metadata(&nutrition_path)
        .map_err(|e| e.to_string())?
        .len();
    let exercise_bytes = fs::metadata(&exercise_path)
        .map_err(|e| e.to_string())?
        .len();
    println!(
        "nutrition: {} alimentos -> {} ({} bytes)",
        foods.len(),
        nutrition_path.display(),
        nutrition_bytes
    );
    println!(
        "exercise: {} ejercicios -> {} ({} bytes)",
        exercises.len(),
        exercise_path.display(),
        exercise_bytes
    );
    Ok(())
}

fn download(url: &str, destination: &PathBuf) -> Result<(), String> {
    println!("descargando {url}");
    let status = Command::new("curl")
        .args(["-fsSL", "--max-time", "180", "-o"])
        .arg(destination)
        .arg(url)
        .status()
        .map_err(|e| format!("no se pudo ejecutar curl: {e}"))?;
    if !status.success() {
        return Err(format!("curl falló al descargar {url}"));
    }
    Ok(())
}

fn extract_zip(zip_path: &PathBuf, destination: &PathBuf) -> Result<(), String> {
    let status = Command::new("unzip")
        .arg("-q")
        .arg("-o")
        .arg(zip_path)
        .arg("-d")
        .arg(destination)
        .status()
        .map_err(|e| format!("no se pudo ejecutar unzip: {e}"))?;
    if !status.success() {
        return Err(format!("unzip falló con {}", zip_path.display()));
    }
    Ok(())
}
