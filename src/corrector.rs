use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use symspell::{AsciiStringStrategy, SymSpell, SymSpellBuilder, Verbosity};

const DICT_DATA: &str = include_str!("../assets/frequency_dictionary_en_82_765.txt");

const COMMON_TYPOS: &[(&str, &str)] = &[
    ("teh", "the"),
    ("hte", "the"),
    ("taht", "that"),
    ("waht", "what"),
    ("wiht", "with"),
    ("jsut", "just"),
    ("adn", "and"),
    ("nad", "and"),
    ("tihs", "this"),
    ("thsi", "this"),
    ("yuo", "you"),
    ("oyu", "you"),
    ("ahve", "have"),
    ("hvae", "have"),
    ("cna", "can"),
    ("wich", "which"),
    ("wether", "whether"),
    ("wheather", "weather"),
    ("thier", "their"),
    ("wierd", "weird"),
    ("recieve", "receive"),
    ("seperate", "separate"),
    ("definately", "definitely"),
    ("definitly", "definitely"),
    ("becuase", "because"),
    ("beacuse", "because"),
    ("becasue", "because"),
    ("imdietly", "immediately"),
    ("imidietly", "immediately"),
    ("immedietly", "immediately"),
    ("immediatly", "immediately"),
    ("windwos", "windows"),
    ("fixiing", "fixing"),
    ("untill", "until"),
    ("occured", "occurred"),
    ("occurence", "occurrence"),
    ("occurrance", "occurrence"),
    ("accomodate", "accommodate"),
    ("neccessary", "necessary"),
    ("necesary", "necessary"),
    ("goverment", "government"),
    ("enviroment", "environment"),
    ("buisness", "business"),
    ("begining", "beginning"),
    ("arguement", "argument"),
    ("independant", "independent"),
    ("priviledge", "privilege"),
    ("suprise", "surprise"),
    ("truely", "truly"),
    ("writting", "writing"),
    ("comming", "coming"),
    ("runing", "running"),
    ("tommorow", "tomorrow"),
    ("tomorow", "tomorrow"),
    ("probaly", "probably"),
    ("probly", "probably"),
    ("actualy", "actually"),
    ("acutally", "actually"),
    ("basicaly", "basically"),
    ("literaly", "literally"),
    ("literraly", "literally"),
    ("esentialy", "essentially"),
    ("completly", "completely"),
    ("absolutly", "absolutely"),
    ("realy", "really"),
    ("apreciate", "appreciate"),
    ("exagerate", "exaggerate"),
    ("embarass", "embarrass"),
    ("maintenence", "maintenance"),
    ("millenium", "millennium"),
    ("perseverence", "perseverance"),
    ("questionaire", "questionnaire"),
    ("recomend", "recommend"),
    ("refered", "referred"),
    ("relevent", "relevant"),
    ("restaraunt", "restaurant"),
    ("vaccuum", "vacuum"),
    ("tounge", "tongue"),
    ("persue", "pursue"),
    ("rythm", "rhythm"),
];

pub struct Corrector {
    symspell: SymSpell<AsciiStringStrategy>,
    ignore_words: HashSet<String>,
    custom_fixes: HashMap<String, String>,
    config: IntensityConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intensity {
    Gentle,
    Balanced,
    Strong,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntensityConfig {
    pub intensity: Intensity,
    pub fix_3_letter_words: bool,
    pub fix_distance_2: bool,
}

impl Default for IntensityConfig {
    fn default() -> Self {
        Self {
            intensity: Intensity::Balanced,
            fix_3_letter_words: true,
            fix_distance_2: true,
        }
    }
}

impl IntensityConfig {
    pub fn from_file(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(contents) => Self::parse(&contents),
            Err(_) => Self::default(),
        }
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        let intensity_str = match self.intensity {
            Intensity::Gentle => "gentle",
            Intensity::Balanced => "balanced",
            Intensity::Strong => "strong",
            Intensity::Max => "max",
        };
        let content = format!(
            "# typofixer configuration\n\
             # intensity: gentle | balanced | strong | max\n\
             intensity = {intensity_str}\n\
             fix_3_letter_words = {}\n\
             fix_distance_2 = {}\n",
            self.fix_3_letter_words, self.fix_distance_2
        );
        fs::write(path, content)
    }

    pub fn parse(contents: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in contents.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let val = val.trim().to_ascii_lowercase();
            match key.as_str() {
                "intensity" => {
                    cfg.intensity = match val.as_str() {
                        "gentle" | "low" | "subtle" => Intensity::Gentle,
                        "balanced" | "default" | "medium" | "normal" => Intensity::Balanced,
                        "strong" | "high" | "aggressive" => Intensity::Strong,
                        "max" | "maximum" | "extreme" => Intensity::Max,
                        _ => cfg.intensity,
                    };
                }
                "fix_3_letter_words" => {
                    if let Some(b) = parse_bool(&val) {
                        cfg.fix_3_letter_words = b;
                    }
                }
                "fix_distance_2" => {
                    if let Some(b) = parse_bool(&val) {
                        cfg.fix_distance_2 = b;
                    }
                }
                _ => {}
            }
        }
        cfg
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

impl Corrector {
    #[cfg(test)]
    pub fn new(ignore_path: Option<&Path>) -> Self {
        Self::with_config(ignore_path, None, IntensityConfig::default())
    }

    pub fn config(&self) -> IntensityConfig {
        self.config
    }

    pub fn set_config(&mut self, config: IntensityConfig) {
        self.config = config;
    }

    pub fn reload_lists(&mut self, ignore_path: Option<&Path>, fixes_path: Option<&Path>) {
        self.ignore_words = load_ignore_words(ignore_path);
        self.custom_fixes = load_custom_fixes(fixes_path);
    }

    pub fn with_config(
        ignore_path: Option<&Path>,
        fixes_path: Option<&Path>,
        config: IntensityConfig,
    ) -> Self {
        let mut symspell: SymSpell<AsciiStringStrategy> = SymSpellBuilder::default()
            .max_dictionary_edit_distance(2)
            .prefix_length(7)
            .build()
            .expect("Failed to initialize SymSpell");

        for line in DICT_DATA.trim_start_matches('\u{FEFF}').lines() {
            if !line.is_empty() {
                symspell.load_dictionary_line(line, 0, 1, " ");
            }
        }

        let ignore_words = load_ignore_words(ignore_path);
        let custom_fixes = load_custom_fixes(fixes_path);

        Self {
            symspell,
            ignore_words,
            custom_fixes,
            config,
        }
    }

    pub fn correct(&self, word: &str) -> Option<String> {
        if word.is_empty() {
            return None;
        }

        if !self.custom_fixes.is_empty()
            && word.chars().all(|c| c.is_ascii_alphabetic())
            && !word.chars().all(|c| c.is_ascii_uppercase())
            && !word.chars().skip(1).any(|c| c.is_ascii_uppercase())
        {
            let lower = word.to_ascii_lowercase();
            if !self.ignore_words.contains(&lower) {
                if let Some(target) = self.custom_fixes.get(&lower) {
                    return Some(apply_case(word, target));
                }
            }
        }

        if word.len() < 3 {
            return None;
        }

        if !word.chars().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }

        if word.chars().all(|c| c.is_ascii_uppercase()) {
            return None;
        }

        if word.chars().skip(1).any(|c| c.is_ascii_uppercase()) {
            return None;
        }

        let lower = word.to_ascii_lowercase();

        if self.ignore_words.contains(&lower) {
            return None;
        }

        if let Some(&(_, target)) = COMMON_TYPOS.iter().find(|&&(typo, _)| typo == lower) {
            if !self.ignore_words.contains(target) {
                return Some(apply_case(word, target));
            }
        }

        let suggestions = self.symspell.lookup(&lower, Verbosity::All, 2);

        if suggestions
            .iter()
            .any(|s| s.distance == 0 || s.term == lower)
        {
            return None;
        }

        let mut scored: Vec<(f64, i64, i64, &str)> = suggestions
            .iter()
            .filter(|s| s.term.chars().all(|c| c.is_ascii_alphabetic()))
            .map(|s| {
                let s_score = candidate_score(&lower, &s.term, s.distance, s.count);
                (s_score, s.distance, s.count, s.term.as_str())
            })
            .collect();

        if scored.is_empty() {
            return None;
        }

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        let (top_score, top_dist, top_count, top_term) = scored[0];

        let confident = if lower.len() == 3 {
            if !self.config.fix_3_letter_words || top_dist != 1 {
                false
            } else {
                let is_trans = is_adjacent_transposition(&lower, top_term);
                let (min_count, min_gap) = match self.config.intensity {
                    Intensity::Gentle => (10_000_000, 1.00),
                    Intensity::Balanced => (if is_trans { 1_000_000 } else { 5_000_000 }, 0.70),
                    Intensity::Strong => (if is_trans { 400_000 } else { 1_500_000 }, 0.45),
                    Intensity::Max => (150_000, 0.20),
                };
                let dominant = scored.len() == 1 || (top_score - scored[1].0) >= min_gap;
                top_count >= min_count && dominant
            }
        } else if top_dist == 1 {
            let (min_count, min_gap) = match self.config.intensity {
                Intensity::Gentle => (1_000_000, 0.95),
                Intensity::Balanced => (300_000, 0.65),
                Intensity::Strong => (100_000, 0.40),
                Intensity::Max => (30_000, 0.20),
            };
            let dominant = scored.len() == 1 || (top_score - scored[1].0) >= min_gap;
            top_count >= min_count && dominant
        } else {
            if !self.config.fix_distance_2 {
                false
            } else {
                let (min_len, min_count, min_gap) = match self.config.intensity {
                    Intensity::Gentle => (usize::MAX, i64::MAX, f64::INFINITY),
                    Intensity::Balanced => (5, 2_000_000, 0.90),
                    Intensity::Strong => (4, 500_000, 0.55),
                    Intensity::Max => (4, 150_000, 0.30),
                };
                let dominant = scored.len() == 1 || (top_score - scored[1].0) >= min_gap;
                lower.len() >= min_len && top_count >= min_count && dominant
            }
        };

        if !confident {
            return None;
        }

        Some(apply_case(word, top_term))
    }
}

fn candidate_score(input: &str, cand: &str, distance: i64, count: i64) -> f64 {
    let mut score = (count.max(1) as f64).log10();

    if distance == 1 {
        if is_adjacent_transposition(input, cand) || is_double_char_edit(input, cand) {
            score += 0.80;
        } else if is_qwerty_adjacent_sub(input, cand) {
            score += 0.50;
        }
        if input.as_bytes().first() == cand.as_bytes().first() {
            score += 0.30;
        }
    } else if distance >= 2 {
        score -= 2.20;
        if input.as_bytes().first() == cand.as_bytes().first() {
            score += 0.20;
        }
    }

    score
}

fn is_adjacent_transposition(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() || ab.len() < 2 {
        return false;
    }
    let mut i = 0;
    while i < ab.len() && ab[i] == bb[i] {
        i += 1;
    }
    if i + 1 >= ab.len() {
        return false;
    }
    ab[i] == bb[i + 1] && ab[i + 1] == bb[i] && ab[i + 2..] == bb[i + 2..]
}

fn is_double_char_edit(a: &str, b: &str) -> bool {
    let (longer, shorter) = if a.len() == b.len() + 1 {
        (a.as_bytes(), b.as_bytes())
    } else if b.len() == a.len() + 1 {
        (b.as_bytes(), a.as_bytes())
    } else {
        return false;
    };

    for i in 0..longer.len() {
        let is_dup = (i > 0 && longer[i] == longer[i - 1])
            || (i + 1 < longer.len() && longer[i] == longer[i + 1]);
        if is_dup && longer[..i] == shorter[..i] && longer[i + 1..] == shorter[i..] {
            return true;
        }
    }
    false
}

fn is_qwerty_adjacent_sub(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff_idx = None;
    for i in 0..ab.len() {
        if ab[i] != bb[i] {
            if diff_idx.is_some() {
                return false;
            }
            diff_idx = Some(i);
        }
    }
    let Some(idx) = diff_idx else {
        return false;
    };
    let Some((x1, y1)) = qwerty_pos(ab[idx]) else {
        return false;
    };
    let Some((x2, y2)) = qwerty_pos(bb[idx]) else {
        return false;
    };
    let dx = x1 - x2;
    let dy = y1 - y2;
    (dx * dx + dy * dy) <= 2.25
}

fn qwerty_pos(c: u8) -> Option<(f32, f32)> {
    let rows: [&[u8]; 3] = [b"qwertyuiop", b"asdfghjkl", b"zxcvbnm"];
    let offsets = [0.0_f32, 0.25, 0.75];
    for (row_idx, row) in rows.iter().enumerate() {
        if let Some(col_idx) = row.iter().position(|&b| b == c) {
            return Some((col_idx as f32 + offsets[row_idx], row_idx as f32));
        }
    }
    None
}

fn load_ignore_words(ignore_path: Option<&Path>) -> HashSet<String> {
    let mut ignore_words = HashSet::new();
    if let Some(path) = ignore_path {
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    ignore_words.insert(trimmed.to_ascii_lowercase());
                }
            }
        }
    }
    ignore_words
}

fn load_custom_fixes(fixes_path: Option<&Path>) -> HashMap<String, String> {
    let mut fixes = HashMap::new();
    if let Some(path) = fixes_path {
        if let Ok(contents) = fs::read_to_string(path) {
            for raw_line in contents.lines() {
                let line = raw_line.split('#').next().unwrap_or("").trim();
                if line.is_empty() {
                    continue;
                }
                let Some((from, to)) = line.split_once('=') else {
                    continue;
                };
                let from = from.trim().to_ascii_lowercase();
                let to = to.trim();
                if !from.is_empty() && !to.is_empty() {
                    fixes.insert(from, to.to_string());
                }
            }
        }
    }
    fixes
}

fn apply_case(original: &str, target: &str) -> String {
    let is_title_case = original.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    if is_title_case {
        capitalize_first(target)
    } else {
        target.to_string()
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::with_capacity(s.len());
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn fixes_common_typos_and_preserves_case() {
        let c = Corrector::new(None);
        assert_eq!(c.correct("teh"), Some("the".to_string()));
        assert_eq!(c.correct("Liek"), Some("Like".to_string()));
        assert_eq!(c.correct("windwos"), Some("windows".to_string()));
        assert_eq!(c.correct("fixiing"), Some("fixing".to_string()));
        assert_eq!(c.correct("immedietly"), Some("immediately".to_string()));
        assert_eq!(c.correct("imdietly"), Some("immediately".to_string()));
        assert_eq!(c.correct("imidietly"), Some("immediately".to_string()));
        assert_eq!(c.correct("recieve"), Some("receive".to_string()));
        assert_eq!(c.correct("seperate"), Some("separate".to_string()));
        assert_eq!(c.correct("definately"), Some("definitely".to_string()));
        assert_eq!(c.correct("becuase"), Some("because".to_string()));
        assert_eq!(c.correct("wiht"), Some("with".to_string()));
        assert_eq!(c.correct("probaly"), Some("probably".to_string()));
    }

    #[test]
    fn skips_valid_short_caps_numbers_camel_and_symbols() {
        let c = Corrector::new(None);
        assert_eq!(c.correct("the"), None);
        assert_eq!(c.correct("form"), None);
        assert_eq!(c.correct("ok"), None);
        assert_eq!(c.correct("a"), None);
        assert_eq!(c.correct("NASA"), None);
        assert_eq!(c.correct("TEH"), None);
        assert_eq!(c.correct("123"), None);
        assert_eq!(c.correct("v1"), None);
        assert_eq!(c.correct("hello_world"), None);
        assert_eq!(c.correct("myVar"), None);
        assert_eq!(c.correct("GitHub"), None);
        assert_eq!(c.correct("iPhone"), None);
        assert_eq!(c.correct("ctx"), None);
        assert_eq!(c.correct("cfg"), None);
        assert_eq!(c.correct("tsx"), None);
        assert_eq!(c.correct("idk"), None);
        assert_eq!(c.correct("tbh"), None);
    }

    #[test]
    fn respects_ignore_file() {
        let mut path = std::env::temp_dir();
        path.push("typofixer_test_ignore.txt");
        {
            let mut f = fs::File::create(&path).unwrap();
            writeln!(f, "# comment").unwrap();
            writeln!(f, "teh").unwrap();
            writeln!(f, "  windwos  ").unwrap();
        }

        let c = Corrector::new(Some(&path));
        assert_eq!(c.correct("teh"), None);
        assert_eq!(c.correct("Teh"), None);
        assert_eq!(c.correct("windwos"), None);
        assert_eq!(c.correct("Liek"), Some("Like".to_string()));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn parses_config_and_respects_intensity() {
        let cfg = IntensityConfig::parse(
            "
            # sample config
            intensity = strong
            fix_3_letter_words = false
            fix_distance_2 = true
            ",
        );
        assert_eq!(cfg.intensity, Intensity::Strong);
        assert!(!cfg.fix_3_letter_words);
        assert!(cfg.fix_distance_2);

        let gentle = Corrector::with_config(
            None,
            None,
            IntensityConfig {
                intensity: Intensity::Gentle,
                fix_3_letter_words: false,
                fix_distance_2: false,
            },
        );
        assert_eq!(gentle.correct("teh"), Some("the".to_string()));
        assert_eq!(gentle.correct("fom"), None);

        let max = Corrector::with_config(
            None,
            None,
            IntensityConfig {
                intensity: Intensity::Max,
                fix_3_letter_words: true,
                fix_distance_2: true,
            },
        );
        assert_eq!(max.correct("windwos"), Some("windows".to_string()));
    }

    #[test]
    fn applies_custom_fixes_file() {
        let mut path = std::env::temp_dir();
        path.push("typofixer_test_fixes.txt");
        {
            let mut f = fs::File::create(&path).unwrap();
            writeln!(f, "# custom fixes").unwrap();
            writeln!(f, "user=myniceusername").unwrap();
            writeln!(f, "ok = okay").unwrap();
        }

        let c = Corrector::with_config(None, Some(&path), IntensityConfig::default());
        assert_eq!(c.correct("user"), Some("myniceusername".to_string()));
        assert_eq!(c.correct("User"), Some("Myniceusername".to_string()));
        assert_eq!(c.correct("ok"), Some("okay".to_string()));
        assert_eq!(c.correct("Ok"), Some("Okay".to_string()));

        let _ = fs::remove_file(&path);
    }
}
