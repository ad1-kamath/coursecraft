//! Built-in variables: the one registry of their names, kinds, groups and
//! descriptions.
//!
//! Every built-in is declared once, in the `builtins!` table below. The table
//! generates the [`Builtin`] enum and its lookups, so the runtime's value
//! function (`coursecraft-logic`), validation, importers and the editor all
//! read the same list, and adding a variant without a runtime value is a
//! compile error there (the runtime matches on [`Builtin`] exhaustively).
//! Runtime semantics are specified in `docs/spec/triggers.md`, "Built-in
//! variables".

use crate::ValueKind;

/// Where a built-in belongs; the editor lists built-ins by group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BuiltinGroup {
    /// The whole course: position, progress, score, time.
    Course,
    /// The current slide's scene.
    Scene,
    /// The current slide.
    Slide,
    /// The player's slide menu (slides hidden from the menu are left out).
    Menu,
    /// The question on the current slide.
    Question,
    /// The course quiz and its results.
    Quiz,
    /// The learner.
    Learner,
    /// The player.
    Player,
}

impl BuiltinGroup {
    /// Every group, in the order the editor lists them.
    pub const ALL: [Self; 8] = [
        Self::Course,
        Self::Scene,
        Self::Slide,
        Self::Menu,
        Self::Question,
        Self::Quiz,
        Self::Learner,
        Self::Player,
    ];

    /// The group's English label (the UI translates it).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Course => "Course",
            Self::Scene => "Scene",
            Self::Slide => "Slide",
            Self::Menu => "Menu",
            Self::Question => "Question",
            Self::Quiz => "Quiz",
            Self::Learner => "Learner",
            Self::Player => "Player",
        }
    }
}

macro_rules! builtins {
    ($( $variant:ident => $name:literal, $kind:ident, $group:ident, $desc:literal; )*) => {
        /// A built-in, read-only variable computed by the runtime.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Builtin {
            $( #[doc = $desc] $variant, )*
        }

        /// Every built-in, in the order the editor lists them.
        pub const BUILTINS: &[Builtin] = &[ $( Builtin::$variant, )* ];

        impl Builtin {
            /// The name used in triggers, conditions and `%Name%` references.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $( Self::$variant => $name, )* }
            }

            /// The kind of value it holds.
            #[must_use]
            pub const fn kind(self) -> ValueKind {
                match self { $( Self::$variant => ValueKind::$kind, )* }
            }

            /// The group the editor lists it under.
            #[must_use]
            pub const fn group(self) -> BuiltinGroup {
                match self { $( Self::$variant => BuiltinGroup::$group, )* }
            }

            /// One English sentence saying what it holds (the UI translates it).
            #[must_use]
            pub const fn description(self) -> &'static str {
                match self { $( Self::$variant => $desc, )* }
            }
        }
    };
}

builtins! {
    CourseTitle => "Course.Title", Text, Course, "The course title.";
    CourseId => "Course.Id", Text, Course, "The course identifier, as reported to the LMS or LRS.";
    CourseDate => "Course.Date", Text, Course, "Today's date (YYYY-MM-DD), set by the player.";
    CourseSlideNumber => "Course.SlideNumber", Number, Course, "The current slide's position in the course (1 is the first slide).";
    CourseTotalSlides => "Course.TotalSlides", Number, Course, "How many slides the course plays.";
    CourseSlidesViewed => "Course.SlidesViewed", Number, Course, "How many of the course's slides the learner has viewed.";
    CourseProgress => "Course.Progress", Number, Course, "The percentage of the course's slides the learner has viewed (0 to 100).";
    CourseTotalScenes => "Course.TotalScenes", Number, Course, "How many scenes the course has.";
    CourseScenesViewed => "Course.ScenesViewed", Number, Course, "How many scenes the learner has visited.";
    CourseScorePoints => "Course.ScorePoints", Number, Course, "The learner's score in points.";
    CourseScorePercent => "Course.ScorePercent", Number, Course, "The learner's score as a percentage (0 to 100).";
    CourseTimeSpentMs => "Course.TimeSpentMs", Number, Course, "Milliseconds the learner has spent in the course this session.";
    SceneNumber => "Scene.Number", Number, Scene, "The current scene's position in the course (1 is the first scene).";
    SceneTitle => "Scene.Title", Text, Scene, "The current scene's title.";
    SceneSlideNumber => "Scene.SlideNumber", Number, Scene, "The current slide's position in its scene.";
    SceneTotalSlides => "Scene.TotalSlides", Number, Scene, "How many slides the current scene plays.";
    SceneSlidesViewed => "Scene.SlidesViewed", Number, Scene, "How many of the current scene's slides the learner has viewed.";
    SceneProgress => "Scene.Progress", Number, Scene, "The percentage of the current scene's slides the learner has viewed (0 to 100).";
    SceneTimeSpentMs => "Scene.TimeSpentMs", Number, Scene, "Milliseconds the learner has spent in the current scene this session.";
    SlideId => "Slide.Id", Text, Slide, "The current slide's identifier.";
    SlideTitle => "Slide.Title", Text, Slide, "The current slide's title.";
    SlideReference => "Slide.Reference", Text, Slide, "The current slide's scene and slide number, such as 2.3.";
    SlideElapsedMs => "Slide.ElapsedMs", Number, Slide, "The current slide's timeline position in milliseconds.";
    SlideTimeSpentMs => "Slide.TimeSpentMs", Number, Slide, "Milliseconds the learner has spent on the current slide this session, over all visits.";
    MenuSlideNumber => "Menu.SlideNumber", Number, Menu, "The current slide's number in the menu (0 when it is hidden from the menu).";
    MenuTotalSlides => "Menu.TotalSlides", Number, Menu, "How many slides the menu lists.";
    MenuSlidesViewed => "Menu.SlidesViewed", Number, Menu, "How many of the menu's slides the learner has viewed.";
    MenuProgress => "Menu.Progress", Number, Menu, "The percentage of the menu's slides the learner has viewed (0 to 100).";
    QuestionAnswered => "Question.Answered", Bool, Question, "True once the question on the current slide has been submitted.";
    QuestionCorrect => "Question.Correct", Bool, Question, "True when the last answer to the question on the current slide was correct.";
    QuestionAttempts => "Question.Attempts", Number, Question, "How many times the question on the current slide has been submitted.";
    QuestionPoints => "Question.Points", Number, Question, "The points awarded for the question on the current slide.";
    QuizPassed => "Quiz.Passed", Bool, Quiz, "True when the learner's score reaches the passing score.";
    QuizPassingPercent => "Quiz.PassingPercent", Number, Quiz, "The passing score as a percentage.";
    QuizPassingPoints => "Quiz.PassingPoints", Number, Quiz, "The fewest points that pass.";
    QuizMaxPoints => "Quiz.MaxPoints", Number, Quiz, "The most points the quiz can award.";
    QuizAttempts => "Quiz.Attempts", Number, Quiz, "How many times the learner has submitted the quiz this session.";
    QuizReviewing => "Quiz.Reviewing", Bool, Quiz, "True while the learner is reviewing the quiz answers.";
    LearnerName => "Learner.Name", Text, Learner, "The learner's name from the LMS (empty when unknown).";
    PlayerLanguage => "Player.Language", Text, Player, "The course language code, such as en or it-IT.";
    PlayerRightToLeft => "Player.RightToLeft", Bool, Player, "True when the course language reads right to left.";
}

impl Builtin {
    /// The built-in called `name`, if any (names are case-sensitive).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        BUILTINS.iter().copied().find(|b| b.name() == name)
    }

    /// Whether the value is a clock that moves on every tick. Its
    /// `variable_changes` event fires once per whole second, not per tick.
    #[must_use]
    pub const fn is_clock(self) -> bool {
        matches!(
            self,
            Self::CourseTimeSpentMs
                | Self::SceneTimeSpentMs
                | Self::SlideElapsedMs
                | Self::SlideTimeSpentMs
        )
    }
}

/// The kind of the built-in called `name`, if any.
#[must_use]
pub fn builtin_variable_kind(name: &str) -> Option<ValueKind> {
    Builtin::from_name(name).map(Builtin::kind)
}

/// Normalise a BCP 47 language tag for text layout and page metadata: trim
/// surrounding whitespace, then accept at most 64 ASCII characters of
/// `[A-Za-z0-9-_]`; anything else (empty, longer, or with other characters)
/// gives `None`. The 64-character cap matches the validator and the editor
/// ([`crate::is_language_tag_valid`]), so every tag they accept is used the
/// same way everywhere. Course files are untrusted input, so a hostile tag
/// must never reach a layout job or an HTML attribute.
#[must_use]
pub fn normalize_language_tag(tag: &str) -> Option<String> {
    let trimmed = tag.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

/// Whether a BCP 47 language tag names a right-to-left script language.
///
/// An explicit script subtag (the four-letter subtag after the primary
/// language, such as `Latn` or `Arab`) decides the direction on its own:
/// `fa-Latn` and `ar-Latn` are left to right even though Persian and Arabic
/// usually read right to left, while `az-Arab` and `ku-Arab` are right to
/// left even though Azerbaijani and Kurdish usually read left to right.
/// Without a script subtag the primary language decides.
#[must_use]
pub fn language_is_right_to_left(tag: &str) -> bool {
    let mut parts = tag.split(['-', '_']);
    let primary = parts.next().unwrap_or_default();
    let mut parts = parts.peekable();
    if (2..=3).contains(&primary.len()) {
        for _ in 0..3 {
            if parts
                .next_if(|p| p.len() == 3 && p.bytes().all(|b| b.is_ascii_alphabetic()))
                .is_none()
            {
                break;
            }
        }
    }
    if let Some(script) = parts.next()
        && script.len() == 4
        && script.chars().all(|c| c.is_ascii_alphabetic())
    {
        return matches!(
            script.to_ascii_lowercase().as_str(),
            "arab" | "hebr" | "thaa" | "syrc" | "nkoo"
        );
    }
    matches!(
        primary.to_ascii_lowercase().as_str(),
        "ar" | "he" | "iw" | "fa" | "ur" | "yi" | "ji" | "ps" | "dv" | "sd" | "ug" | "ckb" | "syr"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_dotted_and_round_trip() {
        let mut seen = std::collections::HashSet::new();
        for &b in BUILTINS {
            assert!(seen.insert(b.name()), "duplicate {}", b.name());
            assert!(b.name().contains('.'), "{} has no dot", b.name());
            assert_eq!(Builtin::from_name(b.name()), Some(b));
            assert!(!b.description().is_empty());
            assert!(b.name().starts_with(b.group().label()));
        }
        assert_eq!(Builtin::from_name("course.progress"), None);
    }

    #[test]
    fn m104_s1_normalize_language_tag_rejects_hostile_input() {
        assert_eq!(
            normalize_language_tag("  he-IL\t").as_deref(),
            Some("he-IL")
        );
        assert_eq!(normalize_language_tag("ar").as_deref(), Some("ar"));
        assert_eq!(normalize_language_tag("../../x"), None);
        assert_eq!(normalize_language_tag(&"a".repeat(500)), None);
        assert_eq!(normalize_language_tag("en\u{1}US"), None);
        assert_eq!(normalize_language_tag("en US"), None);
        assert_eq!(normalize_language_tag("العربية"), None);
        assert_eq!(normalize_language_tag(""), None);
        assert_eq!(normalize_language_tag("   "), None);
        let longest_ok = "a".repeat(64);
        assert_eq!(
            normalize_language_tag(&longest_ok).as_deref(),
            Some(longest_ok.as_str())
        );
        assert_eq!(normalize_language_tag(&"a".repeat(65)), None);
    }

    #[test]
    fn m104_s1_language_dir_is_rtl_only_for_rtl_languages() {
        for tag in ["ar", "he-IL", "fa", "ur"] {
            assert!(language_is_right_to_left(tag), "{tag} should be rtl");
        }
        for tag in ["en", "ja", "hi"] {
            assert!(!language_is_right_to_left(tag), "{tag} should be ltr");
        }
    }

    #[test]
    fn right_to_left_languages() {
        assert!(language_is_right_to_left("ar"));
        assert!(language_is_right_to_left("he-IL"));
        assert!(language_is_right_to_left("ar-x-Latn"));
        assert!(!language_is_right_to_left("ar-aao-Latn"));
        assert!(language_is_right_to_left("az-Arab"));
        assert!(language_is_right_to_left("ku-Arab"));
        assert!(!language_is_right_to_left("it-IT"));
        assert!(!language_is_right_to_left(""));
    }
}

#[cfg(test)]
mod hunt0180_d_tests {
    use super::*;

    #[test]
    fn hunt0180_d_explicit_latin_script_is_not_right_to_left() {
        assert!(
            !language_is_right_to_left("fa-Latn"),
            "fa-Latn is Persian written in Latin script; the explicit script subtag wins"
        );
        assert!(
            !language_is_right_to_left("ar-Latn"),
            "ar-Latn is Arabic written in Latin script"
        );
    }
}
