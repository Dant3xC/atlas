use atlas_core::tools::{
    call_tool, tool_specs, ExerciseDataset, ExerciseEntry, FoodDataset, FoodEntry, Synonym,
    ToolCapture, ToolContext, ToolError,
};
use atlas_core::{Area, CaptureKind, DayEntry, GoalEntry, Profile};

fn profile() -> Profile {
    Profile {
        check_in: 7,
        areas: vec![Area::Salud, Area::Dinero],
        goals: vec![GoalEntry {
            area: Area::Salud,
            text: "Turno con el médico".into(),
        }],
        daily_minutes: 30,
        normal_day: "Trabajo, almuerzo y un rato de lectura".into(),
        priority: Area::Salud,
    }
}

fn today() -> DayEntry {
    let mut day = DayEntry::new(
        "2026-01-05",
        vec![
            "Salud: Definí un horario fijo para moverte.".into(),
            "Reservá 30 minutos para vos, sin pantalla.".into(),
            "Contale a ATLAS cómo te fue.".into(),
        ],
    );
    day.toggle(0).unwrap();
    day.set_mood(7).unwrap();
    day.set_note("Me trabé con lo segundo".into());
    day
}

fn context() -> ToolContext {
    let mut cafe_day = DayEntry::new("2026-01-04", vec!["Algo".into()]);
    cafe_day.toggle(0).unwrap();
    cafe_day.set_note("Tomar café después de almorzar");
    ToolContext {
        profile: Some(profile()),
        today: Some(today()),
        streak: 2,
        captures: vec![
            ToolCapture {
                kind: CaptureKind::Gasto,
                text: "Gasté 1500.5 en comida".into(),
                amount: Some(1500.5),
                due_date: None,
            },
            ToolCapture {
                kind: CaptureKind::Gasto,
                text: "Gasté 2500 en transporte".into(),
                amount: Some(2500.0),
                due_date: None,
            },
            ToolCapture {
                kind: CaptureKind::Recordatorio,
                text: "Turno con el médico".into(),
                amount: None,
                due_date: Some("2026-01-05".into()),
            },
            ToolCapture {
                kind: CaptureKind::Recordatorio,
                text: "Pagar la luz".into(),
                amount: None,
                due_date: Some("2026-01-04".into()),
            },
            ToolCapture {
                kind: CaptureKind::Recordatorio,
                text: "Viaje el mes que viene".into(),
                amount: None,
                due_date: Some("2026-02-01".into()),
            },
            ToolCapture {
                kind: CaptureKind::Idea,
                text: "Una app para organizar la heladera".into(),
                amount: None,
                due_date: None,
            },
        ],
        days: vec![today(), cafe_day],
        retrieval: Vec::new(),
        food_dataset: None,
        exercise_dataset: None,
    }
}

#[test]
fn tool_specs_lists_the_closed_registry_with_schemas() {
    let specs = tool_specs();
    let names: Vec<&str> = specs.iter().map(|spec| spec.name).collect();
    assert_eq!(
        names,
        vec![
            "estado_del_dia",
            "gastos",
            "recordatorio",
            "capturas",
            "buscar",
            "nutricion",
            "ejercicio",
            "registrar_dia",
        ]
    );
    for spec in &specs {
        assert!(!spec.description.trim().is_empty(), "{}", spec.name);
        assert_eq!(spec.args.schema_type, "object", "{}", spec.name);
    }

    let by_name = |name: &str| specs.iter().find(|spec| spec.name == name).unwrap();

    let estado = by_name("estado_del_dia");
    assert!(estado.args.required.is_empty());
    assert!(estado.args.properties.is_empty());

    let gastos = by_name("gastos");
    assert!(gastos.args.required.is_empty());

    let recordatorio = by_name("recordatorio");
    assert!(recordatorio.args.properties.contains_key("fecha"));
    assert!(recordatorio.args.required.is_empty());

    let capturas = by_name("capturas");
    let tipo = &capturas.args.properties["tipo"];
    assert_eq!(tipo.json_type, "string");
    assert_eq!(
        tipo.choices,
        Some(&["Idea", "Tarea", "Recordatorio", "Gasto"][..])
    );
    let limite = &capturas.args.properties["limite"];
    assert_eq!(limite.json_type, "integer");
    assert_eq!(limite.minimum, Some(1));
    assert_eq!(limite.maximum, Some(100));

    let buscar = by_name("buscar");
    assert_eq!(buscar.args.required, vec!["consulta"]);

    let nutricion = by_name("nutricion");
    assert_eq!(nutricion.args.required, vec!["alimento"]);
    let gramos = &nutricion.args.properties["gramos"];
    assert_eq!(gramos.minimum, Some(1));
    assert_eq!(gramos.maximum, Some(5000));

    let ejercicio = by_name("ejercicio");
    assert_eq!(ejercicio.args.required, vec!["actividad", "minutos"]);
    let minutos = &ejercicio.args.properties["minutos"];
    assert_eq!(minutos.minimum, Some(1));
    assert_eq!(minutos.maximum, Some(1440));
    let peso = &ejercicio.args.properties["peso_kg"];
    assert_eq!(peso.minimum, Some(20));
    assert_eq!(peso.maximum, Some(300));

    let registrar = by_name("registrar_dia");
    assert_eq!(registrar.args.required, vec!["animo"]);
    let animo = &registrar.args.properties["animo"];
    assert_eq!(animo.json_type, "integer");
    assert_eq!(animo.minimum, Some(1));
    assert_eq!(animo.maximum, Some(10));
    assert!(registrar.args.properties.contains_key("nota"));
}

#[test]
fn estado_del_dia_returns_grounded_numbers() {
    let mut ctx = context();
    let result = call_tool("estado_del_dia", "{}", &mut ctx).unwrap();
    assert_eq!(result.tool, "estado_del_dia");
    assert!(result.answer.contains("1/3"), "{}", result.answer);
    assert!(result.answer.contains("7/10"), "{}", result.answer);
    assert!(result.answer.contains("racha de 2"), "{}", result.answer);
    assert!(result.answer.contains("30"), "{}", result.answer);
    assert!(result.answer.contains("Salud"), "{}", result.answer);
    assert!(result.answer.contains("Me trabé con lo segundo"), "{}", result.answer);
    assert!(result.sources.is_empty());
}

#[test]
fn gastos_sums_stored_expenses_with_sources() {
    let mut ctx = context();
    let result = call_tool("gastos", "{}", &mut ctx).unwrap();
    assert_eq!(result.tool, "gastos");
    assert!(result.answer.contains("4000.5"), "{}", result.answer);
    assert!(result.answer.contains("2 gastos"), "{}", result.answer);
    assert_eq!(result.sources.len(), 2);

    let mut empty = context();
    empty.captures.retain(|c| c.kind != CaptureKind::Gasto);
    let none = call_tool("gastos", "{}", &mut empty).unwrap();
    assert!(none.answer.contains("Todavía no tenés gastos"), "{}", none.answer);
    assert!(none.sources.is_empty());
}

#[test]
fn recordatorio_lists_due_and_overdue_for_the_date() {
    let mut ctx = context();
    let default_date = call_tool("recordatorio", "{}", &mut ctx).unwrap();
    assert!(default_date.answer.contains("Pagar la luz"), "{}", default_date.answer);
    assert!(default_date.answer.contains("Turno con el médico"), "{}", default_date.answer);
    assert!(!default_date.answer.contains("Viaje el mes que viene"), "{}", default_date.answer);
    assert_eq!(default_date.sources.len(), 2);

    let explicit = call_tool("recordatorio", r#"{"fecha":"2026-02-01"}"#, &mut ctx).unwrap();
    assert!(explicit.answer.contains("Viaje el mes que viene"), "{}", explicit.answer);
    assert_eq!(explicit.sources.len(), 3);

    let before = ctx.clone();
    let err = call_tool("recordatorio", r#"{"fecha":"2026-02-30"}"#, &mut ctx).unwrap_err();
    assert!(matches!(err, ToolError::InvalidArgument(_)), "{err:?}");
    assert_eq!(ctx, before);
}

#[test]
fn capturas_filters_by_kind_and_limit_with_schema_bounds() {
    let mut ctx = context();
    let filtered = call_tool("capturas", r#"{"tipo":"Gasto","limite":1}"#, &mut ctx).unwrap();
    assert_eq!(filtered.sources.len(), 1);
    assert!(filtered.answer.contains("1500.5"), "{}", filtered.answer);
    assert!(!filtered.answer.contains("2500"), "{}", filtered.answer);

    let all = call_tool("capturas", "{}", &mut ctx).unwrap();
    assert!(all.answer.contains("6"), "{}", all.answer);
    assert_eq!(all.sources.len(), 6);

    let before = ctx.clone();
    let low = call_tool("capturas", r#"{"limite":0}"#, &mut ctx).unwrap_err();
    assert!(matches!(low, ToolError::OutOfRange(_)), "{low:?}");
    let high = call_tool("capturas", r#"{"limite":101}"#, &mut ctx).unwrap_err();
    assert!(matches!(high, ToolError::OutOfRange(_)), "{high:?}");
    let bad_kind = call_tool("capturas", r#"{"tipo":"Otro"}"#, &mut ctx).unwrap_err();
    assert!(matches!(bad_kind, ToolError::InvalidArgument(_)), "{bad_kind:?}");
    assert_eq!(ctx, before);
}

#[test]
fn buscar_finds_captures_notes_and_goals_grounded() {
    let mut ctx = context();
    let med = call_tool("buscar", r#"{"consulta":"medico"}"#, &mut ctx).unwrap();
    assert_eq!(med.tool, "buscar");
    assert!(med.answer.contains("Turno con el médico"), "{}", med.answer);
    assert!(med.sources.iter().any(|s| s.kind == "captura"));
    assert!(med.sources.iter().any(|s| s.kind == "meta"));

    let cafe = call_tool("buscar", r#"{"consulta":"cafe"}"#, &mut ctx).unwrap();
    assert!(cafe.answer.contains("Tomar café después de almorzar"), "{}", cafe.answer);
    assert!(cafe.sources.iter().any(|s| s.kind == "nota" && s.source == "2026-01-04"));

    let none = call_tool("buscar", r#"{"consulta":"inexistente"}"#, &mut ctx).unwrap();
    assert!(none.answer.contains("No encontré nada"), "{}", none.answer);
    assert!(none.sources.is_empty());

    let before = ctx.clone();
    let missing = call_tool("buscar", "{}", &mut ctx).unwrap_err();
    assert!(matches!(missing, ToolError::MissingArgument(ref key) if key == "consulta"), "{missing:?}");
    let empty = call_tool("buscar", r#"{"consulta":"   "}"#, &mut ctx).unwrap_err();
    assert!(matches!(empty, ToolError::InvalidArgument(_)), "{empty:?}");
    assert_eq!(ctx, before);
}

#[test]
fn nutricion_answers_from_local_table_and_discloses_missing_dataset() {
    let mut ctx = context();
    let apple = call_tool("nutricion", r#"{"alimento":"manzana","gramos":150}"#, &mut ctx).unwrap();
    assert_eq!(apple.tool, "nutricion");
    assert!(apple.answer.contains("manzana"), "{}", apple.answer);
    assert!(apple.answer.contains("78"), "{}", apple.answer);
    assert!(apple.answer.contains("0.45"), "{}", apple.answer);
    assert!(apple.answer.contains("21"), "{}", apple.answer);
    assert!(
        apple.answer.to_lowercase().contains("conjunto de datos empaquetado"),
        "{}",
        apple.answer
    );
    assert!(
        apple.answer.to_lowercase().contains("todavía no está instalado")
            || apple.answer.to_lowercase().contains("todavia no esta instalado"),
        "{}",
        apple.answer
    );

    let default_qty = call_tool("nutricion", r#"{"alimento":"manzana"}"#, &mut ctx).unwrap();
    assert!(default_qty.answer.contains("100 g"), "{}", default_qty.answer);
    assert!(default_qty.answer.contains("52"), "{}", default_qty.answer);

    let unknown = call_tool("nutricion", r#"{"alimento":"quinoa"}"#, &mut ctx).unwrap();
    let lower = unknown.answer.to_lowercase();
    assert!(lower.contains("quinoa"), "{}", unknown.answer);
    assert!(lower.contains("no tengo") || lower.contains("no está en"), "{}", unknown.answer);
    assert!(lower.contains("conjunto de datos empaquetado"), "{}", unknown.answer);
    assert!(!lower.contains("kcal"), "debe no inventar macros: {}", unknown.answer);

    let before = ctx.clone();
    let missing = call_tool("nutricion", "{}", &mut ctx).unwrap_err();
    assert!(matches!(missing, ToolError::MissingArgument(ref key) if key == "alimento"), "{missing:?}");
    let zero = call_tool("nutricion", r#"{"alimento":"manzana","gramos":0}"#, &mut ctx).unwrap_err();
    assert!(matches!(zero, ToolError::OutOfRange(_)), "{zero:?}");
    let too_much = call_tool("nutricion", r#"{"alimento":"manzana","gramos":5001}"#, &mut ctx).unwrap_err();
    assert!(matches!(too_much, ToolError::OutOfRange(_)), "{too_much:?}");
    assert_eq!(ctx, before);
}

#[test]
fn ejercicio_answers_from_local_table_and_discloses_missing_dataset() {
    let mut ctx = context();
    let walk = call_tool("ejercicio", r#"{"actividad":"caminar","minutos":30}"#, &mut ctx).unwrap();
    assert_eq!(walk.tool, "ejercicio");
    assert!(walk.answer.contains("30 minutos"), "{}", walk.answer);
    assert!(walk.answer.contains("120"), "{}", walk.answer);
    let lower = walk.answer.to_lowercase();
    assert!(lower.contains("conjunto de datos empaquetado"), "{}", walk.answer);
    assert!(lower.contains("todavía no está instalado") || lower.contains("todavia no esta instalado"), "{}", walk.answer);

    let heavy = call_tool(
        "ejercicio",
        r#"{"actividad":"caminar","minutos":30,"peso_kg":100}"#,
        &mut ctx,
    )
    .unwrap();
    assert!(heavy.answer.contains("171"), "{}", heavy.answer);

    let unknown = call_tool(
        "ejercicio",
        r#"{"actividad":"paracaidismo","minutos":30}"#,
        &mut ctx,
    )
    .unwrap();
    let unknown_lower = unknown.answer.to_lowercase();
    assert!(unknown_lower.contains("paracaidismo"), "{}", unknown.answer);
    assert!(unknown_lower.contains("conjunto de datos empaquetado"), "{}", unknown.answer);
    assert!(!unknown_lower.contains("kcal"), "debe no inventar calorías: {}", unknown.answer);

    let before = ctx.clone();
    let missing_minutes = call_tool("ejercicio", r#"{"actividad":"caminar"}"#, &mut ctx).unwrap_err();
    assert!(
        matches!(missing_minutes, ToolError::MissingArgument(ref key) if key == "minutos"),
        "{missing_minutes:?}"
    );
    let zero = call_tool("ejercicio", r#"{"actividad":"caminar","minutos":0}"#, &mut ctx).unwrap_err();
    assert!(matches!(zero, ToolError::OutOfRange(_)), "{zero:?}");
    let too_long = call_tool("ejercicio", r#"{"actividad":"caminar","minutos":1441}"#, &mut ctx).unwrap_err();
    assert!(matches!(too_long, ToolError::OutOfRange(_)), "{too_long:?}");
    let light = call_tool(
        "ejercicio",
        r#"{"actividad":"caminar","minutos":30,"peso_kg":10}"#,
        &mut ctx,
    )
    .unwrap_err();
    assert!(matches!(light, ToolError::OutOfRange(_)), "{light:?}");
    assert_eq!(ctx, before);
}

#[test]
fn nutricion_uses_packaged_dataset_with_spanish_synonyms_and_cites_source() {
    let mut ctx = context();
    ctx.food_dataset = Some(FoodDataset {
        source: "USDA FoodData Central Foundation Foods".into(),
        license: "Public domain (CC0 1.0)".into(),
        entries: vec![
            FoodEntry {
                name: "Apples, red delicious, with skin, raw".into(),
                kcal: 59.0,
                protein: 0.3,
                carbs: 14.4,
                fat: 0.2,
            },
            FoodEntry {
                name: "Rice, white, long grain, unenriched, raw".into(),
                kcal: 365.0,
                protein: 7.1,
                carbs: 80.0,
                fat: 0.66,
            },
        ],
        synonyms: vec![
            Synonym {
                term: "arroz".into(),
                target: "rice white long grain".into(),
            },
            Synonym {
                term: "manzana".into(),
                target: "apple red delicious".into(),
            },
        ],
    });

    let rice = call_tool("nutricion", r#"{"alimento":"arroz","gramos":200}"#, &mut ctx).unwrap();
    assert!(rice.answer.contains("Rice, white, long grain"), "{}", rice.answer);
    assert!(rice.answer.contains("730"), "{}", rice.answer);
    assert!(rice.answer.contains("USDA FoodData Central Foundation Foods"), "{}", rice.answer);
    assert!(
        !rice.answer.to_lowercase().contains("todavía no está instalado")
            && !rice.answer.to_lowercase().contains("todavia no esta instalado"),
        "{}",
        rice.answer
    );
    assert!(
        rice.sources
            .iter()
            .any(|s| s.kind == "dataset" && s.source.contains("USDA FoodData Central")),
        "{:?}",
        rice.sources
    );

    let apple = call_tool("nutricion", r#"{"alimento":"manzana"}"#, &mut ctx).unwrap();
    assert!(apple.answer.contains("Apples, red delicious"), "{}", apple.answer);
    assert!(apple.answer.contains("59"), "{}", apple.answer);

    let unknown = call_tool("nutricion", r#"{"alimento":"quinoa"}"#, &mut ctx).unwrap();
    let unknown_lower = unknown.answer.to_lowercase();
    assert!(unknown_lower.contains("quinoa"), "{}", unknown.answer);
    assert!(!unknown_lower.contains("kcal"), "no inventa macros: {}", unknown.answer);
    assert!(unknown.answer.contains("USDA FoodData Central Foundation Foods"), "{}", unknown.answer);
}

#[test]
fn ejercicio_uses_packaged_dataset_with_spanish_synonyms_and_cites_source() {
    let mut ctx = context();
    ctx.exercise_dataset = Some(ExerciseDataset {
        source: "free-exercise-db".into(),
        license: "Public domain (Unlicense)".into(),
        entries: vec![
            ExerciseEntry {
                name: "Running, Outdoor".into(),
                category: "cardio".into(),
                level: "beginner".into(),
                equipment: "body only".into(),
                primary_muscles: "quadriceps".into(),
                met: 9.8,
            },
            ExerciseEntry {
                name: "Bodyweight Squat".into(),
                category: "strength".into(),
                level: "beginner".into(),
                equipment: "body only".into(),
                primary_muscles: "quadriceps".into(),
                met: 5.0,
            },
        ],
        synonyms: vec![
            Synonym {
                term: "correr".into(),
                target: "running outdoor".into(),
            },
            Synonym {
                term: "sentadillas".into(),
                target: "bodyweight squat".into(),
            },
        ],
    });

    let run = call_tool(
        "ejercicio",
        r#"{"actividad":"correr","minutos":30,"peso_kg":70}"#,
        &mut ctx,
    )
    .unwrap();
    assert!(run.answer.contains("Running, Outdoor"), "{}", run.answer);
    assert!(run.answer.contains("360.15"), "{}", run.answer);
    assert!(run.answer.contains("free-exercise-db"), "{}", run.answer);
    assert!(
        !run.answer.to_lowercase().contains("todavía no está instalado")
            && !run.answer.to_lowercase().contains("todavia no esta instalado"),
        "{}",
        run.answer
    );
    assert!(
        run.sources
            .iter()
            .any(|s| s.kind == "dataset" && s.source.contains("free-exercise-db")),
        "{:?}",
        run.sources
    );

    let squat = call_tool(
        "ejercicio",
        r#"{"actividad":"sentadillas","minutos":20}"#,
        &mut ctx,
    )
    .unwrap();
    assert!(squat.answer.contains("Bodyweight Squat"), "{}", squat.answer);
    assert!(squat.answer.contains("122.5"), "{}", squat.answer);

    let unknown = call_tool(
        "ejercicio",
        r#"{"actividad":"paracaidismo","minutos":30}"#,
        &mut ctx,
    )
    .unwrap();
    let unknown_lower = unknown.answer.to_lowercase();
    assert!(unknown_lower.contains("paracaidismo"), "{}", unknown.answer);
    assert!(!unknown_lower.contains("kcal"), "no inventa calorías: {}", unknown.answer);
    assert!(unknown.answer.contains("free-exercise-db"), "{}", unknown.answer);
}

#[test]
fn registrar_dia_updates_day_and_rejects_bad_input_without_changes() {
    let mut ctx = context();
    let before_bad = ctx.clone();
    let too_high = call_tool("registrar_dia", r#"{"animo":11}"#, &mut ctx).unwrap_err();
    assert!(matches!(too_high, ToolError::OutOfRange(_)), "{too_high:?}");
    assert_eq!(ctx, before_bad);

    let missing = call_tool("registrar_dia", r#"{"nota":"hola"}"#, &mut ctx).unwrap_err();
    assert!(matches!(missing, ToolError::MissingArgument(ref key) if key == "animo"), "{missing:?}");
    assert_eq!(ctx, before_bad);

    let bad_roll = call_tool("registrar_dia", r#"{"animo":8,"otro":1}"#, &mut ctx).unwrap_err();
    assert!(matches!(bad_roll, ToolError::InvalidArgument(_)), "{bad_roll:?}");
    assert_eq!(ctx, before_bad);

    let result = call_tool("registrar_dia", r#"{"animo":8,"nota":"Bien"}"#, &mut ctx).unwrap();
    assert!(result.answer.contains("8/10"), "{}", result.answer);
    assert!(result.answer.contains("Bien"), "{}", result.answer);
    assert!(result.answer.contains("2026-01-05"), "{}", result.answer);
    assert!(result.answer.contains("1/3"), "{}", result.answer);
    assert_eq!(ctx.today.as_ref().unwrap().mood, Some(8));
    assert_eq!(ctx.today.as_ref().unwrap().note.as_deref(), Some("Bien"));
    let stored = ctx
        .days
        .iter()
        .find(|day| day.date == "2026-01-05")
        .unwrap();
    assert_eq!(stored.mood, Some(8));
    assert_eq!(stored.note.as_deref(), Some("Bien"));
    assert_eq!(ctx.streak, 2);
}

#[test]
fn bad_input_is_rejected_structurally_and_leaves_context_untouched() {
    let mut ctx = context();
    let before = ctx.clone();

    let unknown = call_tool("hacer_cafe", "{}", &mut ctx).unwrap_err();
    assert!(matches!(unknown, ToolError::UnknownTool(ref name) if name == "hacer_cafe"), "{unknown:?}");
    assert_eq!(unknown.code(), "unknown_tool");
    assert!(!unknown.to_string().is_empty());

    let malformed = call_tool("buscar", "{", &mut ctx).unwrap_err();
    assert!(matches!(malformed, ToolError::InvalidArgument(_)), "{malformed:?}");

    let non_object = call_tool("buscar", r#"["consulta"]"#, &mut ctx).unwrap_err();
    assert!(matches!(non_object, ToolError::InvalidArgument(_)), "{non_object:?}");

    let wrong_type = call_tool("buscar", r#"{"consulta":42}"#, &mut ctx).unwrap_err();
    assert!(matches!(wrong_type, ToolError::InvalidArgument(_)), "{wrong_type:?}");

    let extra = call_tool("estado_del_dia", r#"{"pais":"AR"}"#, &mut ctx).unwrap_err();
    assert!(matches!(extra, ToolError::InvalidArgument(_)), "{extra:?}");

    let decimal = call_tool("nutricion", r#"{"alimento":"manzana","gramos":1.5}"#, &mut ctx).unwrap_err();
    assert!(matches!(decimal, ToolError::InvalidArgument(_)), "{decimal:?}");

    let negative = call_tool("nutricion", r#"{"alimento":"manzana","gramos":-10}"#, &mut ctx).unwrap_err();
    assert!(matches!(negative, ToolError::OutOfRange(_)), "{negative:?}");

    assert_eq!(ctx, before);
}
