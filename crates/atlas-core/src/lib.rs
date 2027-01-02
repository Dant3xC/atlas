//! atlas-core — the assistant's brain, written in pure Rust with no I/O.
//!
//! ATLAS starts by getting to know its user: a guided conversation, not a form.
//! Everything here is deterministic and offline (S1), so the whole onboarding
//! works with no network, no API key and no account.

use serde::{Deserialize, Serialize};
use std::fmt;

mod capture;
pub use capture::{classify, Capture, CaptureError, CaptureKind};

mod day;
pub use day::{streak, DayEntry, DayError, DayItem};

pub mod assistant;
pub mod due;
pub mod markdown;
pub mod search;
pub mod semantic;
pub mod tools;
pub mod when;
pub use search::{sanitize_query, text_matches};
pub use semantic::{cosine, top_k, Doc};
pub use due::{due_between, is_due_today};
pub use tools::{
    call_tool, tool_specs, ExerciseDataset, ExerciseEntry, FoodDataset, FoodEntry, Synonym,
    ToolCapture, ToolContext, ToolError, ToolResult, ToolSpec,
};
/// The areas of life ATLAS can work on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Area {
    Salud,
    Trabajo,
    Estudios,
    Dinero,
    Relaciones,
    Proyectos,
    Mente,
}

impl Area {
    pub const ALL: [Area; 7] = [
        Area::Salud,
        Area::Trabajo,
        Area::Estudios,
        Area::Dinero,
        Area::Relaciones,
        Area::Proyectos,
        Area::Mente,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Area::Salud => "Salud",
            Area::Trabajo => "Trabajo",
            Area::Estudios => "Estudios",
            Area::Dinero => "Dinero",
            Area::Relaciones => "Relaciones",
            Area::Proyectos => "Proyectos personales",
            Area::Mente => "Mente y emociones",
        }
    }

    /// First concrete step ATLAS proposes for this area. Deterministic, so the
    /// plan never depends on a paid model.
    pub fn first_step(self) -> &'static str {
        match self {
            Area::Salud => "Definí un horario fijo para moverte, aunque sean 10 minutos.",
            Area::Trabajo => "Escribí en una línea qué tendrías que terminar esta semana.",
            Area::Estudios => "Elegí un solo tema y estudiá 15 minutos hoy.",
            Area::Dinero => "Anotá en qué se te fue la plata ayer.",
            Area::Relaciones => "Escribile a alguien que te importa.",
            Area::Proyectos => "Escribí la idea en tres líneas antes de que se te vaya.",
            Area::Mente => "Anotá tres cosas que te pesan y tres que agradecés.",
        }
    }
}

/// What the conversation is waiting for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PromptKind {
    Score,
    Areas,
    Goal(Area),
    Minutes,
    NormalDay,
    Priority,
    Done,
}

/// One thing ATLAS says, and the kind of answer it expects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prompt {
    pub kind: PromptKind,
    pub text: String,
}

/// One thing the user can answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    Score(u8),
    Areas(Vec<Area>),
    Text(String),
    Minutes(u32),
    Area(Area),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterviewError {
    WrongAnswer,
    OutOfRange,
    Empty,
    AlreadyDone,
    UnknownArea,
}

impl fmt::Display for InterviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            InterviewError::WrongAnswer => "ATLAS no esperaba ese tipo de respuesta.",
            InterviewError::OutOfRange => "Ese valor está fuera de rango.",
            InterviewError::Empty => "Hace falta una respuesta, aunque sea corta.",
            InterviewError::AlreadyDone => "La entrevista ya terminó.",
            InterviewError::UnknownArea => "Esa área no está en tu lista.",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for InterviewError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Step {
    CheckIn,
    Areas,
    Goal(Area),
    Minutes,
    NormalDay,
    Priority,
    Done,
}

/// A goal the user described in their own words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalEntry {
    pub area: Area,
    pub text: String,
}

/// What ATLAS knows about the user after the first conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub check_in: u8,
    pub areas: Vec<Area>,
    pub goals: Vec<GoalEntry>,
    pub daily_minutes: u32,
    pub normal_day: String,
    pub priority: Area,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedGoal {
    pub area: Area,
    pub text: String,
    pub first_step: String,
    pub is_priority: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub goals: Vec<PlannedGoal>,
    pub today: Vec<String>,
}

/// The onboarding interview state machine.
///
/// Serializable so the server can pause a conversation and resume it later.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Interview {
    step: Step,
    check_in: Option<u8>,
    areas: Vec<Area>,
    pending: Vec<Area>,
    goals: Vec<GoalEntry>,
    minutes: Option<u32>,
    normal_day: Option<String>,
    priority: Option<Area>,
    answers: usize,
}

impl Default for Interview {
    fn default() -> Self {
        Self::new()
    }
}

impl Interview {
    pub fn new() -> Self {
        Interview {
            step: Step::CheckIn,
            check_in: None,
            areas: Vec::new(),
            pending: Vec::new(),
            goals: Vec::new(),
            minutes: None,
            normal_day: None,
            priority: None,
            answers: 0,
        }
    }

    pub fn answers_so_far(&self) -> usize {
        self.answers
    }

    /// The areas the user picked, available as soon as they were chosen.
    pub fn chosen_areas(&self) -> &[Area] {
        &self.areas
    }

    /// What ATLAS says right now.
    pub fn current(&self) -> Prompt {
        let text = match self.step {
            Step::CheckIn => "Hola, soy ATLAS. Todavía no sé nada de vos, así que vamos \
                despacio. ¿Cómo te sentís con tu vida hoy, del 1 al 10?"
                .to_string(),
            Step::Areas => self.areas_prompt(),
            Step::Goal(area) => format!(
                "En {}, ¿qué te gustaría que cambie en los próximos 12 meses? \
                 Contame con tus palabras.",
                area.label().to_lowercase()
            ),
            Step::Minutes => "¿Cuánto tiempo real por día tenés para vos? Sé honesto: \
                si son 20 minutos, son 20 minutos."
                .to_string(),
            Step::NormalDay => "¿Cómo es un día normal tuyo, de la mañana a la noche?".to_string(),
            Step::Priority => {
                let options: Vec<&str> = self.goals.iter().map(|g| g.area.label()).collect();
                format!(
                    "De todo lo que me contaste, ¿qué es lo más importante para vos este año? \
                     Puedo ordenarlo por {}.",
                    options.join(", o por ")
                )
            }
            Step::Done => "Listo. Esto es lo que entendí de vos. Cambiá lo que quieras: \
                el plan es tuyo, no mío."
                .to_string(),
        };
        Prompt {
            kind: self.prompt_kind(),
            text,
        }
    }

    fn prompt_kind(&self) -> PromptKind {
        match self.step {
            Step::CheckIn => PromptKind::Score,
            Step::Areas => PromptKind::Areas,
            Step::Goal(area) => PromptKind::Goal(area),
            Step::Minutes => PromptKind::Minutes,
            Step::NormalDay => PromptKind::NormalDay,
            Step::Priority => PromptKind::Priority,
            Step::Done => PromptKind::Done,
        }
    }

    /// The first answer is acknowledged before ATLAS asks for more.
    fn areas_prompt(&self) -> String {
        let head = match self.check_in.unwrap_or(5) {
            1..=4 => "Gracias por la honestidad. No tenemos que resolver todo hoy.",
            5..=7 => "Bien, vamos a ver dónde querés poner tu energía.",
            _ => "Me alegra. Con ese ánimo podemos ir por cosas ambiciosas.",
        };
        format!(
            "{head} ¿En qué áreas te gustaría que trabajemos este año? \
             Podés elegir varias."
        )
    }

    /// Advance the conversation. A rejected answer never moves the state.
    pub fn answer(&mut self, answer: Answer) -> Result<(), InterviewError> {
        match (self.step.clone(), answer) {
            (Step::CheckIn, Answer::Score(n)) => {
                if !(1..=10).contains(&n) {
                    return Err(InterviewError::OutOfRange);
                }
                self.check_in = Some(n);
                self.step = Step::Areas;
            }
            (Step::Areas, Answer::Areas(areas)) => {
                let mut chosen: Vec<Area> = Vec::new();
                for area in areas {
                    if !chosen.contains(&area) {
                        chosen.push(area);
                    }
                }
                if chosen.is_empty() {
                    return Err(InterviewError::Empty);
                }
                self.areas = chosen.clone();
                self.pending = chosen;
                self.step = self.next_goal_step();
            }
            (Step::Goal(expected), Answer::Text(text)) => {
                let text = text.trim().to_string();
                if text.is_empty() {
                    return Err(InterviewError::Empty);
                }
                self.goals.push(GoalEntry {
                    area: expected,
                    text,
                });
                self.step = self.next_goal_step();
            }
            (Step::Minutes, Answer::Minutes(n)) => {
                if !(1..=1440).contains(&n) {
                    return Err(InterviewError::OutOfRange);
                }
                self.minutes = Some(n);
                self.step = Step::NormalDay;
            }
            (Step::NormalDay, Answer::Text(text)) => {
                let text = text.trim().to_string();
                if text.is_empty() {
                    return Err(InterviewError::Empty);
                }
                self.normal_day = Some(text);
                self.step = Step::Priority;
            }
            (Step::Priority, Answer::Area(area)) => {
                if !self.areas.contains(&area) {
                    return Err(InterviewError::UnknownArea);
                }
                self.priority = Some(area);
                self.step = Step::Done;
            }
            (Step::Done, _) => return Err(InterviewError::AlreadyDone),
            _ => return Err(InterviewError::WrongAnswer),
        }
        self.answers += 1;
        Ok(())
    }

    fn next_goal_step(&mut self) -> Step {
        if self.pending.is_empty() {
            Step::Minutes
        } else {
            Step::Goal(self.pending.remove(0))
        }
    }

    /// The profile ATLAS built, once every question was answered.
    pub fn profile(&self) -> Option<Profile> {
        if self.step != Step::Done {
            return None;
        }
        Some(Profile {
            check_in: self.check_in?,
            areas: self.areas.clone(),
            goals: self.goals.clone(),
            daily_minutes: self.minutes?,
            normal_day: self.normal_day.clone()?,
            priority: self.priority?,
        })
    }

    /// The plan is derived from the profile, so edits always show up.
    pub fn plan(&self) -> Option<Plan> {
        let profile = self.profile()?;
        let goals = profile
            .goals
            .iter()
            .map(|goal| PlannedGoal {
                area: goal.area,
                text: goal.text.clone(),
                first_step: goal.area.first_step().to_string(),
                is_priority: goal.area == profile.priority,
            })
            .collect();
        let top = profile.goals.iter().find(|g| g.area == profile.priority)?;
        let today = vec![
            format!("{}: {}", top.area.label(), top.area.first_step()),
            format!(
                "Reservá {} minutos para vos, sin pantalla.",
                profile.daily_minutes
            ),
            "Contale a ATLAS cómo te fue.".to_string(),
        ];
        Some(Plan { goals, today })
    }

    /// Replace a goal's wording. Allowed at any point after it was given.
    pub fn edit_goal(&mut self, area: Area, text: &str) -> Result<(), InterviewError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(InterviewError::Empty);
        }
        match self.goals.iter_mut().find(|g| g.area == area) {
            Some(goal) => {
                goal.text = text.to_string();
                Ok(())
            }
            None => Err(InterviewError::UnknownArea),
        }
    }

    pub fn edit_minutes(&mut self, minutes: u32) -> Result<(), InterviewError> {
        if !(1..=1440).contains(&minutes) {
            return Err(InterviewError::OutOfRange);
        }
        self.minutes = Some(minutes);
        Ok(())
    }
}
