use atlas_core::when::resolve;

// Miércoles 7 de enero de 2026.
const REF: &str = "2026-01-07";

#[test]
fn resolves_today_tomorrow_and_day_after_tomorrow_against_the_reference() {
    assert_eq!(resolve("hoy", REF).as_deref(), Some("2026-01-07"));
    assert_eq!(resolve("mañana", REF).as_deref(), Some("2026-01-08"));
    assert_eq!(
        resolve("pasado mañana", REF).as_deref(),
        Some("2026-01-09")
    );
}

#[test]
fn relative_dates_cross_month_and_year_boundaries() {
    assert_eq!(
        resolve("mañana", "2026-12-31").as_deref(),
        Some("2027-01-01")
    );
    assert_eq!(
        resolve("pasado mañana", "2026-12-30").as_deref(),
        Some("2027-01-01")
    );
}

#[test]
fn ignores_case_and_accents() {
    assert_eq!(resolve("MAÑANA", REF).as_deref(), Some("2026-01-08"));
    assert_eq!(
        resolve("PASADO MAÑANA", REF).as_deref(),
        Some("2026-01-09")
    );
    assert_eq!(resolve("El Lunes", REF).as_deref(), Some("2026-01-12"));
    assert_eq!(
        resolve("el miércoles", REF).as_deref(),
        Some("2026-01-14")
    );
    assert_eq!(
        resolve("EL 5 DE ENERO", REF).as_deref(),
        Some("2027-01-05")
    );
}

#[test]
fn finds_the_date_inside_a_capture() {
    assert_eq!(
        resolve("mañana tengo dentista", REF).as_deref(),
        Some("2026-01-08")
    );
    assert_eq!(
        resolve("Tengo dentista el lunes", REF).as_deref(),
        Some("2026-01-12")
    );
    assert_eq!(
        resolve("turno el 5 de enero", REF).as_deref(),
        Some("2027-01-05")
    );
    assert_eq!(
        resolve("pagar 5/1", "2026-01-03").as_deref(),
        Some("2026-01-05")
    );
    assert_eq!(
        resolve("viaje el 15/3/2027", REF).as_deref(),
        Some("2027-03-15")
    );
}

#[test]
fn a_weekday_takes_the_next_occurrence_strictly_after_the_reference() {
    assert_eq!(
        resolve("el lunes", "2026-01-07").as_deref(),
        Some("2026-01-12")
    );
    assert_eq!(
        resolve("el lunes", "2026-01-12").as_deref(),
        Some("2026-01-19")
    );
}

#[test]
fn a_day_and_month_picks_the_next_such_date() {
    assert_eq!(
        resolve("el 5 de enero", "2026-01-03").as_deref(),
        Some("2026-01-05")
    );
    assert_eq!(
        resolve("el 5 de enero", "2026-01-05").as_deref(),
        Some("2026-01-05")
    );
    assert_eq!(
        resolve("el 5 de enero", "2026-01-07").as_deref(),
        Some("2027-01-05")
    );
}

#[test]
fn numeric_dates_use_day_month_and_infer_the_next_year_when_omitted() {
    assert_eq!(resolve("5/1", "2026-01-03").as_deref(), Some("2026-01-05"));
    assert_eq!(resolve("5/1", "2026-01-07").as_deref(), Some("2027-01-05"));
    assert_eq!(
        resolve("el 15/3/2027", REF).as_deref(),
        Some("2027-03-15")
    );
}

#[test]
fn rejects_dates_that_do_not_exist() {
    assert_eq!(resolve("5/13", REF), None);
    assert_eq!(resolve("31/2", REF), None);
    assert_eq!(resolve("el 30 de febrero", REF), None);
    assert_eq!(resolve("29/2/2027", REF), None);
    assert_eq!(
        resolve("29/2", "2026-01-01").as_deref(),
        Some("2028-02-29")
    );
}

#[test]
fn unclear_text_never_guesses_a_date() {
    assert_eq!(resolve("", REF), None);
    assert_eq!(resolve("tengo dentista", REF), None);
    assert_eq!(resolve("el mes que viene", REF), None);
    assert_eq!(resolve("los lunes gimnasio", REF), None);
    assert_eq!(resolve("el lunes pasado", REF), None);
    assert_eq!(resolve("esta mañana", REF), None);
    assert_eq!(resolve("el 5 de enero y el lunes", REF), None);
    assert_eq!(resolve("mañana", "no-es-fecha"), None);
}
