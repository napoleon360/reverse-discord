use crate::ids::{GuildId, Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub const ADMISSION_QUESTIONS_MAX: usize = 5;
pub const ADMISSION_OPTIONS_MIN: usize = 2;
pub const ADMISSION_OPTIONS_MAX: usize = 10;
pub const ADMISSION_TITLE_MAX_CHARS: usize = 150;
pub const ADMISSION_OPTION_MAX_CHARS: usize = 80;
pub const ADMISSION_ID_MAX_CHARS: usize = 16;
pub const ANSWER_SHORT_MAX_CHARS: usize = 150;
pub const ANSWER_PARAGRAPH_MAX_CHARS: usize = 1_000;
pub const APPLICATION_NOTE_MAX_CHARS: usize = 300;
pub const APPLICATION_CONTACT_MAX_CHARS: usize = 1_000;
pub const APPLICATIONS_PENDING_MAX: i64 = 200;
pub const OWN_APPLICATIONS_PENDING_MAX: i64 = 20;
pub const APPLICATION_WAIT_DAYS: i64 = 30;
pub const APPLICATION_KEEP_DAYS: i64 = 30;
pub const APPLICATION_COOLDOWN_SECS: i64 = 86_400;
pub const APPLICATIONS_PAGE_MAX: i64 = 50;

pub const APPLICATION_REQUIRED_CODE: i32 = 40174;
pub const APPLICATION_REQUIRED: &str = "this server reviews applications: apply instead of joining";
pub const APPLICATION_COOLDOWN_CODE: i32 = 40175;
pub const APPLICATION_COOLDOWN: &str = "this server refused your application: apply again after";
pub const APPLICATIONS_FULL_CODE: i32 = 40176;
pub const APPLICATIONS_FULL: &str = "too many applications are waiting: try again later";
pub const APPLICATION_SETTLED_CODE: i32 = 40177;
pub const APPLICATION_SETTLED: &str = "this application is no longer waiting";
pub const APPLICANT_UNAVAILABLE_CODE: i32 = 40178;
pub const APPLICANT_UNAVAILABLE: &str = "this person cannot join the server at the moment";

pub const MEMBER_APPLICATION_UPDATE: &str = "MEMBER_APPLICATION_UPDATE";
pub const GUILD_APPLICATIONS_UPDATE: &str = "GUILD_APPLICATIONS_UPDATE";

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    #[default]
    Short,
    Paragraph,
    Choice,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationQuestion {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub kind: QuestionKind,
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub multiple: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildAdmission {
    pub guild_id: GuildId,
    #[serde(default)]
    pub applications: bool,
    #[serde(default)]
    pub rules: bool,
    #[serde(default)]
    pub questions: Vec<ApplicationQuestion>,
    #[serde(default)]
    pub pending: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAdmissionRequest {
    pub applications: bool,
    #[serde(default)]
    pub questions: Vec<ApplicationQuestion>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GivenAnswer {
    pub question_id: String,
    #[serde(default)]
    pub question: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyRequest {
    #[serde(default)]
    pub answers: Vec<GivenAnswer>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationAnswer {
    pub question: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationStatus {
    #[default]
    Pending,
    Approved,
    Rejected,
    Withdrawn,
    Expired,
}

impl ApplicationStatus {
    pub const ALL: [Self; 5] = [
        Self::Pending,
        Self::Approved,
        Self::Rejected,
        Self::Withdrawn,
        Self::Expired,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Withdrawn => "withdrawn",
            Self::Expired => "expired",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationSource {
    Invite,
    Vanity,
    Discovery,
}

impl ApplicationSource {
    pub const ALL: [Self; 3] = [Self::Invite, Self::Vanity, Self::Discovery];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Invite => "invite",
            Self::Vanity => "vanity",
            Self::Discovery => "discovery",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.as_str() == raw)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnApplication {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub guild_name: String,
    #[serde(default)]
    pub guild_icon_url: Option<String>,
    pub status: ApplicationStatus,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub created_at: i64,
    pub expires_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reapply_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<ApplicationAnswer>,
}

impl OwnApplication {
    pub fn without_answers(mut self) -> Self {
        self.answers.clear();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationForm {
    pub guild_id: GuildId,
    pub guild_name: String,
    #[serde(default)]
    pub guild_icon_url: Option<String>,
    pub applications: bool,
    #[serde(default)]
    pub questions: Vec<ApplicationQuestion>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub paused: bool,
    pub wait_days: i64,
    pub keep_days: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<OwnApplication>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicPerson {
    pub id: UserId,
    pub username: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberApplication {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub applicant: PublicPerson,
    pub status: ApplicationStatus,
    pub source: ApplicationSource,
    #[serde(default)]
    pub answers: Vec<ApplicationAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<PublicPerson>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contacted_by: Option<PublicPerson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contacted_at: Option<i64>,
    pub created_at: i64,
    pub expires_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberApplicationPage {
    #[serde(default)]
    pub applications: Vec<MemberApplication>,
    pub pending: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_before: Option<Snowflake>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct MemberApplicationQuery {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub before: Option<Snowflake>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectApplicationRequest {
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactApplicantRequest {
    pub content: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildApplicationsEvent {
    pub guild_id: GuildId,
    pub pending: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedApplication {
    pub guild_id: GuildId,
    pub guild_name: String,
    pub status: ApplicationStatus,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub answers: Vec<ApplicationAnswer>,
    pub created_at: i64,
    #[serde(default)]
    pub decided_at: Option<i64>,
}

pub fn valid_id(id: &str) -> bool {
    (1..=ADMISSION_ID_MAX_CHARS).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub fn single_line(raw: &str, name: &str, min: usize, max: usize) -> Result<String, String> {
    let text = raw.trim();
    if !(min..=max).contains(&text.chars().count()) || text.chars().any(char::is_control) {
        return Err(format!(
            "{name} holds between {min} and {max} printable characters"
        ));
    }
    Ok(text.to_string())
}

pub fn several_lines(raw: &str, name: &str, max: usize) -> Result<String, String> {
    let text = raw.replace("\r\n", "\n").trim().to_string();
    let printable = text.chars().all(|c| !c.is_control() || c == '\n');
    if text.chars().count() > max || !printable {
        return Err(format!("{name} holds at most {max} printable characters"));
    }
    Ok(text)
}

pub fn validated_questions(
    raw: &[ApplicationQuestion],
) -> Result<Vec<ApplicationQuestion>, String> {
    if raw.len() > ADMISSION_QUESTIONS_MAX {
        return Err(format!(
            "questions holds at most {ADMISSION_QUESTIONS_MAX} entries"
        ));
    }
    let mut kept: Vec<ApplicationQuestion> = Vec::with_capacity(raw.len());
    for question in raw {
        if !valid_id(&question.id) || kept.iter().any(|known| known.id == question.id) {
            return Err(
                "each question needs its own id of 1 to 16 lowercase letters, digits or dashes"
                    .into(),
            );
        }
        let title = single_line(&question.title, "a question", 1, ADMISSION_TITLE_MAX_CHARS)?;
        let mut options: Vec<String> = Vec::new();
        if question.kind == QuestionKind::Choice {
            for option in &question.options {
                let label = single_line(option, "an option", 1, ADMISSION_OPTION_MAX_CHARS)?;
                if options.contains(&label) {
                    return Err("two options of a question cannot be the same".into());
                }
                options.push(label);
            }
            if !(ADMISSION_OPTIONS_MIN..=ADMISSION_OPTIONS_MAX).contains(&options.len()) {
                return Err(format!(
                    "a choice holds between {ADMISSION_OPTIONS_MIN} and {ADMISSION_OPTIONS_MAX} options"
                ));
            }
        }
        kept.push(ApplicationQuestion {
            id: question.id.clone(),
            title,
            kind: question.kind,
            required: question.required,
            multiple: question.multiple && question.kind == QuestionKind::Choice,
            options,
        });
    }
    Ok(kept)
}

impl GivenAnswer {
    fn replies_to(&self, question: &ApplicationQuestion) -> bool {
        self.question_id == question.id
            && self
                .question
                .as_ref()
                .is_none_or(|seen| *seen == question.title)
    }
}

fn answer_to(
    question: &ApplicationQuestion,
    given: Option<&GivenAnswer>,
) -> Result<ApplicationAnswer, String> {
    let mut answer = ApplicationAnswer {
        question: question.title.clone(),
        ..ApplicationAnswer::default()
    };
    if let Some(given) = given {
        match question.kind {
            QuestionKind::Short => {
                answer.text = single_line(&given.text, "an answer", 0, ANSWER_SHORT_MAX_CHARS)?;
            }
            QuestionKind::Paragraph => {
                answer.text = several_lines(&given.text, "an answer", ANSWER_PARAGRAPH_MAX_CHARS)?;
            }
            QuestionKind::Choice => {
                if given
                    .choices
                    .iter()
                    .any(|choice| !question.options.contains(choice))
                {
                    return Err("an answer names an option that does not exist".into());
                }
                answer.choices = question
                    .options
                    .iter()
                    .filter(|option| given.choices.contains(option))
                    .cloned()
                    .collect();
                if !question.multiple && answer.choices.len() > 1 {
                    return Err("this question takes a single option".into());
                }
            }
        }
    }
    if question.required && answer.text.is_empty() && answer.choices.is_empty() {
        return Err("a required question has no answer".into());
    }
    Ok(answer)
}

pub fn validated_answers(
    questions: &[ApplicationQuestion],
    given: &[GivenAnswer],
) -> Result<Vec<ApplicationAnswer>, String> {
    if given.len() > questions.len()
        || given
            .iter()
            .any(|answer| !questions.iter().any(|known| answer.replies_to(known)))
    {
        return Err("the questions of this server changed: read the form again".into());
    }
    questions
        .iter()
        .map(|question| {
            answer_to(
                question,
                given
                    .iter()
                    .find(|answer| answer.question_id == question.id),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(id: &str, kind: QuestionKind, options: &[&str]) -> ApplicationQuestion {
        ApplicationQuestion {
            id: id.into(),
            title: format!("  Question {id} "),
            kind,
            required: true,
            multiple: false,
            options: options.iter().map(|option| (*option).to_string()).collect(),
        }
    }

    fn given(id: &str, text: &str, choices: &[&str]) -> GivenAnswer {
        GivenAnswer {
            question_id: id.into(),
            question: None,
            text: text.into(),
            choices: choices.iter().map(|choice| (*choice).to_string()).collect(),
        }
    }

    #[test]
    fn questions_are_trimmed_bounded_and_distinct() {
        let kept = validated_questions(&[
            question("age", QuestionKind::Short, &["ignored"]),
            question("jeu", QuestionKind::Choice, &[" Échecs ", "Poker"]),
        ])
        .expect("valid questions");
        assert_eq!(kept[0].title, "Question age");
        assert!(kept[0].options.is_empty());
        assert_eq!(kept[1].options, ["Échecs", "Poker"]);
        let many: Vec<_> = (0..6)
            .map(|index| question(&format!("q{index}"), QuestionKind::Short, &[]))
            .collect();
        assert!(validated_questions(&many).is_err());
        for broken in [
            question("Age", QuestionKind::Short, &[]),
            question("", QuestionKind::Short, &[]),
            question("jeu", QuestionKind::Choice, &["seul"]),
            question("jeu", QuestionKind::Choice, &["a", " a "]),
            ApplicationQuestion {
                title: "x".repeat(ADMISSION_TITLE_MAX_CHARS + 1),
                ..question("long", QuestionKind::Short, &[])
            },
        ] {
            assert!(validated_questions(&[broken]).is_err());
        }
        let twin = question("age", QuestionKind::Short, &[]);
        assert!(validated_questions(&[twin.clone(), twin]).is_err());
        assert!(validated_questions(&[]).expect("no question").is_empty());
    }

    #[test]
    fn answers_follow_the_questions_and_never_name_an_unknown_one() {
        let questions = validated_questions(&[
            question("age", QuestionKind::Short, &[]),
            question("moi", QuestionKind::Paragraph, &[]),
            ApplicationQuestion {
                multiple: true,
                ..question("jeu", QuestionKind::Choice, &["Échecs", "Poker"])
            },
        ])
        .expect("questions");
        let answers = validated_answers(
            &questions,
            &[
                given("jeu", "", &["Poker", "Échecs"]),
                given("moi", " ligne 1\r\nligne 2 ", &[]),
                given("age", " 20 ans ", &["ignored"]),
            ],
        )
        .expect("answers");
        assert_eq!(answers[0].text, "20 ans");
        assert!(answers[0].choices.is_empty());
        assert_eq!(answers[1].text, "ligne 1\nligne 2");
        assert_eq!(answers[2].choices, ["Échecs", "Poker"]);
        for refused in [
            vec![given("age", "20", &[]), given("moi", "x", &[])],
            vec![given("age", "20\n30", &[])],
            vec![given("autre", "x", &[])],
            vec![
                given("age", "20", &[]),
                given("moi", "x", &[]),
                given("jeu", "", &["Tarot"]),
            ],
        ] {
            assert!(validated_answers(&questions, &refused).is_err());
        }
        let single = [ApplicationQuestion {
            multiple: false,
            ..questions[2].clone()
        }];
        assert!(validated_answers(&single, &[given("jeu", "", &["Poker", "Échecs"])]).is_err());
    }

    #[test]
    fn statuses_and_sources_read_back_what_they_write() {
        for status in ApplicationStatus::ALL {
            assert_eq!(ApplicationStatus::parse(status.as_str()), Some(status));
        }
        for source in ApplicationSource::ALL {
            assert_eq!(ApplicationSource::parse(source.as_str()), Some(source));
        }
        assert_eq!(ApplicationStatus::parse("seen"), None);
    }
}
