use atlas_core::{Answer, Area, Interview, PromptKind};

fn choose_areas(iv: &mut Interview, areas: Vec<Area>) {
    let _ = iv.answer(Answer::Score(6));
    let _ = iv.answer(Answer::Areas(areas));
}

#[test]
fn starts_with_a_conversation_not_a_form() {
    let iv = Interview::new();
    let prompt = iv.current();
    assert_eq!(prompt.kind, PromptKind::Score);
    assert!(prompt.text.contains("ATLAS"), "prompt was: {}", prompt.text);
    assert!(prompt.text.contains("¿"), "must ask something: {}", prompt.text);
}

#[test]
fn rejects_out_of_range_check_in_without_moving() {
    let mut iv = Interview::new();
    assert!(iv.answer(Answer::Score(0)).is_err());
    assert!(iv.answer(Answer::Score(11)).is_err());
    assert_eq!(iv.current().kind, PromptKind::Score);
    assert_eq!(iv.answers_so_far(), 0);
}

#[test]
fn asks_only_the_selected_areas_in_order() {
    let mut iv = Interview::new();
    choose_areas(&mut iv, vec![Area::Salud, Area::Dinero]);

    assert_eq!(iv.chosen_areas(), &[Area::Salud, Area::Dinero]);
    assert_eq!(iv.current().kind, PromptKind::Goal(Area::Salud));
    assert!(iv.answer(Answer::Text("Quiero entrenar".into())).is_ok());
    assert_eq!(iv.current().kind, PromptKind::Goal(Area::Dinero));
    assert!(iv.answer(Answer::Text("Quiero ahorrar".into())).is_ok());
    assert_eq!(iv.current().kind, PromptKind::Minutes);
}

#[test]
fn rejects_a_goal_for_an_area_never_selected() {
    let mut iv = Interview::new();
    choose_areas(&mut iv, vec![Area::Salud]);
    assert!(iv.answer(Answer::Text("Quiero entrenar".into())).is_ok());

    // Now ATLAS expects minutes, not another goal.
    let before = iv.current().text.clone();
    assert!(iv.answer(Answer::Text("Algo".into())).is_err());
    assert_eq!(iv.current().text, before);
}

#[test]
fn reflects_before_proposing_a_plan() {
    let mut low = Interview::new();
    let _ = low.answer(Answer::Score(3));
    let reflection = low.current().text.clone();
    assert!(
        reflection.contains("Gracias") || reflection.contains("honestidad"),
        "low score must be acknowledged first: {reflection}"
    );

    let mut high = Interview::new();
    let _ = high.answer(Answer::Score(9));
    assert_ne!(high.current().text, reflection);
}

#[test]
fn plan_has_one_goal_per_area_with_a_first_step() {
    let mut iv = Interview::new();
    choose_areas(&mut iv, vec![Area::Salud, Area::Proyectos]);
    iv.answer(Answer::Text("Correr 5k".into())).unwrap();
    iv.answer(Answer::Text("Lanzar mi app".into())).unwrap();
    iv.answer(Answer::Minutes(30)).unwrap();
    iv.answer(Answer::Text("Trabajo de 9 a 18".into())).unwrap();
    iv.answer(Answer::Area(Area::Proyectos)).unwrap();

    assert_eq!(iv.current().kind, PromptKind::Done);
    let plan = iv.plan().expect("plan must exist when done");
    assert_eq!(plan.goals.len(), 2);
    assert!(plan.goals.iter().all(|g| !g.first_step.is_empty()));
    let top = plan.goals.iter().find(|g| g.area == Area::Proyectos).unwrap();
    assert!(top.is_priority);
}

#[test]
fn today_has_exactly_three_priorities_built_from_answers() {
    let mut iv = Interview::new();
    choose_areas(&mut iv, vec![Area::Salud]);
    iv.answer(Answer::Text("Correr 5k".into())).unwrap();
    iv.answer(Answer::Minutes(25)).unwrap();
    iv.answer(Answer::Text("Trabajo de 9 a 18".into())).unwrap();
    iv.answer(Answer::Area(Area::Salud)).unwrap();

    let plan = iv.plan().unwrap();
    assert_eq!(plan.today.len(), 3);
    assert!(plan.today.iter().any(|t| t.contains("25")), "{:?}", plan.today);
}

#[test]
fn profile_stays_editable_after_the_interview() {
    let mut iv = Interview::new();
    choose_areas(&mut iv, vec![Area::Salud]);
    iv.answer(Answer::Text("Correr 5k".into())).unwrap();
    iv.answer(Answer::Minutes(25)).unwrap();
    iv.answer(Answer::Text("Trabajo de 9 a 18".into())).unwrap();
    iv.answer(Answer::Area(Area::Salud)).unwrap();

    iv.edit_goal(Area::Salud, "Caminar 30 minutos").unwrap();
    let plan = iv.plan().unwrap();
    assert_eq!(plan.goals[0].text, "Caminar 30 minutos");

    iv.edit_minutes(45).unwrap();
    let plan = iv.plan().unwrap();
    assert!(plan.today.iter().any(|t| t.contains("45")), "{:?}", plan.today);
}
