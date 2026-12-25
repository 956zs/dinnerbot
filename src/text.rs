//! Cleaning and validating food names that users type.
//!
//! Anything that ends up inside a bot reply passes through [`validate_food`],
//! which only accepts characters from a few scripts plus harmless symbols.
//! That rules out mentions (`@everyone`, `<@id>`), links, emoji, Discord
//! markdown and invisible or combining characters.

/// Longest food name accepted from chat, in characters.
pub const MAX_FOOD_CHARS: usize = 16;

/// Most options a single "A 還是 B" question may offer.
pub const MAX_OPTIONS: usize = 10;

/// Symbols allowed in a food name besides letters and digits.
const ALLOWED_SYMBOLS: &[char] = &['-', '&', '\'', '·', '‧', '.', '+'];

/// Words that end the food phrase: whatever follows is a new thought or a
/// comment about the food ("牛排很好吃").
#[rustfmt::skip]
const CUT_WORDS: &[&str] = &[
    "但是", "但", "可是", "不過", "因為", "所以", "然後", "結果", "不然", "我", "你覺得", "你說", "大家",
    "很", "好吃", "真的", "有夠",
];

/// Names that begin with a cut word: the steak house 我家牛排.
const NAMES_WITH_CUT_WORDS: &[&str] = &["我家牛排", "大家樂"];

/// Fillers that may precede the food: "要不要吃個火鍋", "還是要吃拉麵".
#[rustfmt::skip]
const LEADING_FILLERS: &[&str] = &[
    "一個", "一碗", "一份", "一頓", "一點", "一些", "一下", "要吃", "想吃", "去吃", "來吃", "個", "些", "吃",
    "要", "想",
];

/// Particles and tags that may follow the food, longest first.
#[rustfmt::skip]
const TRAILING: &[&str] = &[
    "怎麼樣", "可不可以", "好不好", "行不行", "比較好", "可以嗎", "看看", "好嗎", "好了", "如何", "怎樣", "行嗎",
    "才好", "一下", "好呢", "呢", "嗎", "吗", "啊", "阿", "啦", "吧", "呀", "喔", "哦", "耶", "欸", "誒", "勒",
    "咧", "捏", "嘛", "喇", "齁", "囉", "了", "沒", "没", "過", "好",
];

/// Trailing markers meaning the eating already happened: "吃了沒".
const COMPLETED_MARKERS: &[&str] = &["了", "沒", "没", "過"];

/// Trailing markers that turn the phrase into a question.
#[rustfmt::skip]
const QUESTION_MARKERS: &[&str] = &[
    "嗎", "吗", "好嗎", "好不好", "如何", "怎樣", "怎麼樣", "可以嗎", "行嗎", "行不行", "可不可以", "呢",
];

/// Separators between options in "火鍋還是拉麵".
#[rustfmt::skip]
const OPTION_SEPARATORS: &[&str] = &[
    "還是", "或是", "或者", "或", "、", "/", "／", "vs", "VS", "Vs", ",", "，",
];

/// Question words asking for a suggestion: "吃什麼".
#[rustfmt::skip]
const QUESTION_GENERICS: &[&str] = &[
    "什麼", "甚麼", "什么", "啥", "啥子", "蝦米", "哪個", "哪一個", "哪家", "哪間", "哪種", "哪一種",
];

/// Words for "a meal" in general: "吃飯". They only ask for a suggestion
/// when the sentence is a question.
#[rustfmt::skip]
const MEAL_GENERICS: &[&str] = &[
    "飯", "東西", "早餐", "早飯", "午餐", "午飯", "晚餐", "晚飯", "宵夜", "消夜", "正餐", "大餐",
];

/// Question words that make a phrase a question rather than a food.
const QUESTION_WORDS: &[&str] = &["什麼", "甚麼", "什么", "啥", "哪"];

/// Answers that decline instead of naming a food: "火鍋還是不要".
#[rustfmt::skip]
const DISMISSIVE: &[&str] = &[
    "不要", "不吃", "都不要", "算了", "都可以", "都好", "都行", "隨便", "改天", "改天再說", "下次", "下次再說",
];

/// Things people "eat" in Chinese idioms or jokes that are not food.
#[rustfmt::skip]
const NOT_FOOD: &[&str] = &[
    "藥", "屎", "大便", "土", "虧", "醋", "苦", "苦頭", "軟飯", "閉門羹", "鱉", "癟", "香", "驚", "力", "霸王餐",
    "紅牌", "黃牌", "子彈", "螺絲", "官司", "罰單", "老本", "草", "空氣", "西北風", "人", "我", "你", "妳", "他",
    "她", "自己", "好的", "屁",
];

/// Suffixes that mark medicine or worse.
const NOT_FOOD_SUFFIXES: &[&str] = &["藥", "藥丸", "藥水", "屎", "大便", "屁"];

/// Adverbs, demonstratives and quantities that cannot start a food name:
/// "吃很飽", "吃這個", "吃多少", "到底吃不吃".
#[rustfmt::skip]
const NOT_FOOD_PREFIXES: &[&str] = &[
    "很", "太多", "太少", "太飽", "超飽", "好飽", "好多", "真的", "有夠", "蠻", "挺", "不", "沒", "得", "多少",
    "幾", "這", "那", "到底", "還", "先", "再", "也", "都", "又", "一樣", "完", "多一", "多點", "少",
];

/// Characters that start a comment when they appear after the food:
/// "火鍋好開心", "拉麵超讚".
const COMMENT_CHARS: &[char] = &['好', '超', '真', '很'];

/// Characters and words that make a phrase look like a dish.
#[rustfmt::skip]
const FOOD_HINTS: &[&str] = &[
    "飯", "麵", "面", "鍋", "雞", "鴨", "豬", "牛", "羊", "魚", "蝦", "肉", "蛋", "堡", "湯", "餃", "粥", "包",
    "餅", "排", "壽司", "披薩", "炸", "烤", "滷", "丼", "粉", "粿", "糕", "捲", "卷", "串", "燒", "沙拉", "三明治",
    "便當", "咖哩", "豆腐", "餛飩", "吐司", "薯條", "麥當勞", "肯德基", "摩斯", "鹽酥雞", "關東煮", "熱炒",
    "點心", "甜點", "早午餐", "冰", "茶", "咖啡", "粽", "飯糰", "麻辣燙", "蚵仔煎", "甜不辣", "沙威瑪", "熱狗",
    "大麥克", "自助餐", "超商", "超市", "好市多", "必勝客", "達美樂", "鼎泰豐", "海底撈", "吉野家", "八方雲集",
    "薩莉亞", "大家樂", "料理", "吃到飽",
];

/// Places and styles that name a meal only on their own: 泰式按摩 and
/// 全家出門 are no food.
#[rustfmt::skip]
const FOOD_NAMES: &[&str] = &[
    "全家", "小七", "7-11", "711", "夜市", "韓式", "泰式", "日式", "中式", "港式", "美式", "義式",
];

/// Words that only share a character with a dish.
const NOT_DISHES: &[&str] = &[
    "面對面",
    "外面",
    "前面",
    "後面",
    "對面",
    "裡面",
    "見面",
    "排隊",
    "發燒",
];

/// Laughter and tears typed as letters. They follow a question, never a dish.
#[rustfmt::skip]
const REACTIONS: &[&str] = &[
    "XD", "Xd", "xD", "xd", "QQ", "qq", "QAQ", "LOL", "lol", "www", "哈哈", "呵呵", "嗚嗚", "笑死",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodRejection {
    Empty,
    TooLong,
    UnsafeCharacter,
    /// A question word or "a meal": the user wants a suggestion.
    Generic,
    NotFood,
}

/// How a phrase asks for a suggestion instead of naming a food.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generic {
    /// 什麼, 啥, 哪家: always a question.
    Question,
    /// 飯, 東西, 晚餐: a question only when the sentence is one.
    Meal,
}

/// A food phrase with surrounding chatter removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    /// A completed-aspect marker such as 了 or 沒 was removed.
    pub completed: bool,
    /// A question marker such as 嗎 was removed.
    pub question: bool,
    /// Something after the food was cut off ("很飽", "但...").
    pub cut: bool,
}

/// Removes one particle from the end of `text`.
fn strip_particle(text: &str) -> Option<(&str, &'static str)> {
    TRAILING
        .iter()
        .find_map(|tail| text.strip_suffix(tail).map(|rest| (rest, *tail)))
}

/// True for a word that only finishes the one before it: 啊, 好嗎, 了沒.
pub fn is_particles(word: &str) -> bool {
    let mut rest = word;
    while let Some((shorter, _)) = strip_particle(rest) {
        rest = shorter;
    }
    rest.is_empty()
}

/// True for 我家牛排 and 大家樂, which begin like a sentence about someone.
pub fn starts_with_known_name(text: &str) -> bool {
    NAMES_WITH_CUT_WORDS
        .iter()
        .any(|name| text.starts_with(name))
}

/// Removes whitespace, trailing clauses, fillers and particles around a food.
pub fn clean_food(raw: &str) -> Cleaned {
    let mut text: String = raw.chars().filter(|c| !c.is_whitespace()).collect();

    let mut start = 0;
    while let Some(filler) = LEADING_FILLERS
        .iter()
        .find(|filler| text[start..].starts_with(*filler))
    {
        start += filler.len();
    }
    text.drain(..start);

    let name = NAMES_WITH_CUT_WORDS
        .iter()
        .find(|name| text.starts_with(*name))
        .map_or(0, |name| name.len());
    let cut_at = CUT_WORDS
        .iter()
        .filter_map(|word| text[name..].find(word))
        .min();
    if let Some(cut) = cut_at {
        text.truncate(name + cut);
    }

    // "吃到飽" is a buffet, and the 吃 was consumed by the parser.
    if text.starts_with("到飽") {
        text.insert(0, '吃');
    }

    let mut completed = false;
    let mut question = false;
    let mut strip_trailing = |text: &mut String| {
        while let Some((rest, tail)) = strip_particle(text) {
            completed |= COMPLETED_MARKERS.contains(&tail);
            question |= QUESTION_MARKERS.contains(&tail);
            text.truncate(rest.len());
        }
    };
    strip_trailing(&mut text);

    // After the particles are gone, a 好 or 超 past the first character
    // starts a comment: "火鍋好開心". Leading ones belong to the name.
    let comment_at = text
        .char_indices()
        .skip(1)
        .find(|(_, c)| COMMENT_CHARS.contains(c))
        .map(|(index, _)| index);
    if let Some(index) = comment_at {
        text.truncate(index);
        strip_trailing(&mut text);
    }

    Cleaned {
        text,
        completed,
        question,
        cut: cut_at.is_some() || comment_at.is_some(),
    }
}

/// What follows 吃, cleaned: one food, or the options of "火鍋還是拉麵".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Phrase {
    /// The parts between separators, without empty ones. Not validated yet.
    pub parts: Vec<String>,
    /// See [`Cleaned`].
    pub completed: bool,
    pub question: bool,
    pub cut: bool,
}

impl Phrase {
    /// The foods to choose from, validated and each only once.
    pub fn options(&self) -> Result<Vec<String>, FoodRejection> {
        collect_options(&self.parts, validate_food).map_err(|refused| refused.reason)
    }
}

/// Splits a phrase from chat at its option separators and cleans every part.
pub fn clean_phrase(raw: &str) -> Phrase {
    let mut phrase = Phrase::default();
    for part in split_options(raw) {
        let cleaned = clean_food(&part);
        // Before the flags: the 了 of 算了 does not mean "already eaten".
        if let Some(word) = DISMISSIVE
            .iter()
            .find(|word| part == **word || cleaned.text == **word)
        {
            phrase.parts.push((*word).to_owned());
            continue;
        }
        phrase.completed |= cleaned.completed;
        phrase.question |= cleaned.question;
        // "火鍋還是超商" offers two options, "火鍋還是超貴" is a comment.
        let is_comment = !phrase.parts.is_empty()
            && cleaned.text.starts_with(COMMENT_CHARS)
            && !looks_like_food(&cleaned.text);
        if !cleaned.text.is_empty() && !is_comment {
            phrase.parts.push(cleaned.text);
        }
        // After a comment 還是 means "still": "火鍋真的還是太貴".
        if cleaned.cut || is_comment {
            phrase.cut = true;
            break;
        }
    }
    phrase
}

/// Drops a reaction right after an open question: "什麼😂", "什麼<@id>",
/// "什麼XD". A named food is left as it is and refused later.
pub fn without_reaction(phrase: &str) -> &str {
    let reaction = phrase
        .char_indices()
        .map(|(index, _)| index)
        .find(|index| starts_with_reaction(&phrase[*index..]));
    match reaction {
        Some(index)
            if generic_kind(&clean_food(&phrase[..index]).text) == Some(Generic::Question) =>
        {
            &phrase[..index]
        }
        _ => phrase,
    }
}

/// Emoji, mentions and other symbols, or laughter. A closing quote means the
/// question is only quoted, and a separator that options follow.
pub fn starts_with_reaction(text: &str) -> bool {
    REACTIONS.iter().any(|reaction| text.starts_with(reaction))
        || (!starts_with_separator(text)
            && text
                .chars()
                .next()
                .is_some_and(|c| !is_food_char(c) && !"」』”’\"".contains(c)))
}

/// Tells whether the phrase asks for a suggestion: 什麼, 點什麼, 啥東西, 飯...
pub fn generic_kind(food: &str) -> Option<Generic> {
    let mut core = food;
    for prefix in ["一點", "點", "一些", "些"] {
        core = core.strip_prefix(prefix).unwrap_or(core);
    }
    for suffix in ["東西", "比較好", "好"] {
        core = core.strip_suffix(suffix).unwrap_or(core);
    }

    if QUESTION_GENERICS.contains(&core) {
        Some(Generic::Question)
    } else if core.is_empty() || MEAL_GENERICS.contains(&core) {
        Some(Generic::Meal)
    } else {
        None
    }
}

pub fn is_generic(food: &str) -> bool {
    generic_kind(food).is_some()
}

/// Letters and digits from the scripts food names are written in. Anything
/// else (emoji, symbols, invisible fillers, combining marks, right-to-left
/// text) is refused.
fn is_food_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || ALLOWED_SYMBOLS.contains(&c)
        || matches!(c,
            '\u{4E00}'..='\u{9FFF}'   // CJK unified ideographs
            | '\u{3400}'..='\u{4DBF}' // CJK extension A
            | '\u{F900}'..='\u{FAFF}' // CJK compatibility ideographs
            | '\u{3041}'..='\u{3096}' // hiragana
            | '\u{30A1}'..='\u{30FA}' // katakana
            | '\u{30FC}'              // katakana long vowel mark
            | '\u{AC00}'..='\u{D7A3}' // hangul syllables
            | '\u{FF10}'..='\u{FF19}' // fullwidth digits
            | '\u{FF21}'..='\u{FF3A}' // fullwidth A-Z
            | '\u{FF41}'..='\u{FF5A}' // fullwidth a-z
            | '\u{00C0}'..='\u{00D6}' // Latin-1 letters such as é
            | '\u{00D8}'..='\u{00F6}'
            | '\u{00F8}'..='\u{00FF}')
}

/// Folds text for loose matching: full-width letters and digits become
/// ASCII, and everything is lowercased. "ＩＫＥＡ", "IKEA" and "ikea" match.
pub fn fold(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{FF10}'..='\u{FF19}' | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}' => {
                char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c)
            }
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Text made only of food-name characters, 1 to `max_chars` long. Used for
/// server menus and avoided keywords, which skip the chat-specific checks.
pub fn is_safe_food_text(text: &str, max_chars: usize) -> bool {
    let length = text.chars().count();
    length > 0 && length <= max_chars && text.chars().all(is_food_char)
}

/// Checks that a food name cleaned from chat is safe and sensible to echo.
pub fn validate_food(food: &str) -> Result<(), FoodRejection> {
    validate_name(food)?;
    if NOT_FOOD_PREFIXES
        .iter()
        .any(|prefix| food.starts_with(prefix))
    {
        return Err(FoodRejection::NotFood);
    }
    Ok(())
}

/// The checks that also hold for a name typed into a command. Only
/// [`FoodRejection::UnsafeCharacter`] means that it must not be echoed.
fn validate_name(food: &str) -> Result<(), FoodRejection> {
    if food.is_empty() {
        return Err(FoodRejection::Empty);
    }
    if is_generic(food) {
        return Err(FoodRejection::Generic);
    }
    if !food.chars().all(is_food_char) {
        return Err(FoodRejection::UnsafeCharacter);
    }
    if food.chars().count() > MAX_FOOD_CHARS {
        return Err(FoodRejection::TooLong);
    }
    // A lone Latin letter or digit is a typo or a fragment, not a dish.
    if food.chars().count() < 2 && food.is_ascii() {
        return Err(FoodRejection::NotFood);
    }
    if QUESTION_WORDS.iter().any(|word| food.contains(word))
        || NOT_FOOD.contains(&food)
        || NOT_FOOD_SUFFIXES
            .iter()
            .any(|suffix| food.ends_with(suffix))
    {
        return Err(FoodRejection::NotFood);
    }
    Ok(())
}

/// A rough check that a phrase names a dish, used where there is no "吃"
/// to go on ("晚餐火鍋還是拉麵").
pub fn looks_like_food(text: &str) -> bool {
    let rest = NOT_DISHES
        .iter()
        .fold(text.to_owned(), |rest, word| rest.replace(word, ""));
    FOOD_NAMES.contains(&text) || FOOD_HINTS.iter().any(|hint| rest.contains(hint))
}

/// True for a name in Latin letters such as KFC, but not for "18" or "XD".
pub fn is_latin_name(text: &str) -> bool {
    let name = fold(text);
    name.is_ascii()
        && name.contains(|c: char| c.is_ascii_alphabetic())
        && !starts_with_reaction(text)
        && validate_food(text).is_ok()
}

pub fn has_option_separator(text: &str) -> bool {
    OPTION_SEPARATORS
        .iter()
        .any(|separator| text.contains(separator))
}

pub fn starts_with_separator(text: &str) -> bool {
    OPTION_SEPARATORS
        .iter()
        .any(|separator| text.starts_with(separator))
}

pub fn ends_with_separator(text: &str) -> bool {
    OPTION_SEPARATORS
        .iter()
        .any(|separator| text.ends_with(separator))
}

/// The raw parts between option separators and spaces; some may be empty.
pub fn split_options(text: &str) -> Vec<String> {
    let mut normalized = text.to_owned();
    for separator in OPTION_SEPARATORS {
        normalized = normalized.replace(separator, "\n");
    }
    normalized
        .split(char::is_whitespace)
        .map(str::to_owned)
        .collect()
}

/// An option that cannot be used, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub name: String,
    pub reason: FoodRejection,
}

/// Validates options and drops repeats.
///
/// Open and declining parts such as "還是什麼" or "還是不要" are dropped. 飯
/// counts as a dish next to another option: "飯還是麵". Any part that is
/// unsafe, too long or not food rejects the whole list, so nothing odd gets
/// echoed.
fn collect_options(
    parts: &[String],
    validate: fn(&str) -> Result<(), FoodRejection>,
) -> Result<Vec<String>, Refused> {
    let mut options: Vec<String> = Vec::new();
    for part in parts {
        if DISMISSIVE.contains(&part.as_str()) {
            continue;
        }
        match validate(part) {
            Ok(()) => {}
            Err(FoodRejection::Generic) if generic_kind(part) == Some(Generic::Meal) => {}
            Err(FoodRejection::Empty | FoodRejection::Generic) => continue,
            Err(reason) => {
                return Err(Refused {
                    name: part.clone(),
                    reason,
                })
            }
        }
        if !options.iter().any(|option| fold(option) == fold(part)) {
            options.push(part.clone());
        }
    }
    if options.len() == 1 && is_generic(&options[0]) {
        options.clear();
    }
    Ok(options)
}

/// Splits "火鍋還是拉麵" from chat into cleaned, validated, unique options.
pub fn parse_options(text: &str) -> Result<Vec<String>, FoodRejection> {
    clean_phrase(text).options()
}

/// Splits what a user typed into a command into unique options.
///
/// The names are meant as they are, so 我家牛排 and 好多蛋三明治 stay whole.
/// Only 吃 in front and question words at the end ("火鍋好嗎？") are removed.
pub fn parse_typed_options(text: &str) -> Result<Vec<String>, Refused> {
    let names: Vec<String> = split_options(text)
        .iter()
        .map(|part| typed_name(part).to_owned())
        .collect();
    collect_options(&names, validate_name)
}

fn typed_name(part: &str) -> &str {
    let mut name = part.trim_end_matches(['?', '？']);
    while let Some((rest, tail)) = strip_particle(name) {
        if !QUESTION_MARKERS.contains(&tail) {
            break;
        }
        name = rest;
    }
    ["要吃", "想吃", "去吃", "來吃", "吃"]
        .iter()
        .find_map(|verb| name.strip_prefix(verb))
        .filter(|rest| !rest.starts_with("到飽"))
        .unwrap_or(name)
}

/// Checks text from the data file before it is used in replies: no markup,
/// mentions or control characters, and a reasonable length.
pub fn is_safe_display_text(text: &str, max_chars: usize) -> bool {
    const FORBIDDEN: &[char] = &['@', '<', '>', '`', '*', '_', '~', '|', '\\', '[', ']', '#'];
    let length = text.chars().count();
    length > 0
        && length <= max_chars
        && !text.contains("://")
        && text
            .chars()
            .all(|c| !c.is_control() && !FORBIDDEN.contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(raw: &str) -> String {
        clean_food(raw).text
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn clean_strips_particles_and_whitespace() {
        assert_eq!(cleaned("火鍋嗎"), "火鍋");
        assert_eq!(cleaned(" 拉麵 啊"), "拉麵");
        assert_eq!(cleaned("麥當勞好了"), "麥當勞");
        assert_eq!(cleaned("火鍋好不好啦"), "火鍋");
    }

    #[test]
    fn clean_strips_leading_fillers() {
        assert_eq!(cleaned("個火鍋"), "火鍋");
        assert_eq!(cleaned("一碗牛肉麵"), "牛肉麵");
        assert_eq!(cleaned("要吃拉麵"), "拉麵");
    }

    #[test]
    fn clean_cuts_at_new_clauses_and_comments() {
        assert_eq!(cleaned("什麼但我想要大便"), "什麼");
        assert_eq!(cleaned("火鍋因為好冷"), "火鍋");
        assert_eq!(cleaned("牛排很開心"), "牛排");
        assert_eq!(cleaned("便當很好吃"), "便當");
        assert!(clean_food("很飽").cut);
        assert!(!clean_food("火鍋").cut);
    }

    #[test]
    fn clean_cuts_comments_after_the_food() {
        assert_eq!(cleaned("火鍋好開心"), "火鍋");
        assert_eq!(cleaned("拉麵超讚"), "拉麵");
        assert_eq!(cleaned("火鍋好好吃喔"), "火鍋");
        assert!(clean_food("火鍋好開心").cut);
        // Leading 好 is part of the name, and 好不好 is a question.
        assert_eq!(cleaned("好多蛋三明治"), "好多蛋三明治");
        let question = clean_food("火鍋好不好");
        assert_eq!(question.text, "火鍋");
        assert!(question.question);
        assert!(!question.cut);
    }

    #[test]
    fn clean_restores_all_you_can_eat() {
        assert_eq!(cleaned("到飽"), "吃到飽");
    }

    #[test]
    fn clean_flags_completed_and_question_markers() {
        let completed = clean_food("了沒");
        assert!(completed.completed);
        assert_eq!(completed.text, "");

        let question = clean_food("火鍋嗎");
        assert!(question.question);
        assert!(!question.completed);

        // 好了 means "decided", not "already eaten".
        assert!(!clean_food("麥當勞好了").completed);
    }

    #[test]
    fn clean_handles_empty_input() {
        assert_eq!(
            clean_food(""),
            Cleaned {
                text: String::new(),
                completed: false,
                question: false,
                cut: false
            }
        );
        assert_eq!(cleaned("   "), "");
    }

    #[test]
    fn generic_kinds_are_told_apart() {
        for phrase in [
            "什麼",
            "啥",
            "點什麼",
            "一點什麼東西",
            "些什麼",
            "什麼好",
            "哪家",
        ] {
            assert_eq!(generic_kind(phrase), Some(Generic::Question), "{phrase}");
        }
        for phrase in ["飯", "東西", "點東西", "晚餐", ""] {
            assert_eq!(generic_kind(phrase), Some(Generic::Meal), "{phrase}");
        }
        assert_eq!(generic_kind("火鍋"), None);
        assert_eq!(generic_kind("什麼藥"), None);
    }

    #[test]
    fn validate_accepts_ordinary_food() {
        for food in [
            "火鍋",
            "牛肉麵",
            "OREO冰炫風",
            "Costco熱狗",
            "85度C",
            "炸和牛棒球堡",
            "ラーメン",
            "떡볶이",
            "crème",
            "吃到飽",
            "太陽餅",
        ] {
            assert_eq!(validate_food(food), Ok(()), "{food}");
        }
    }

    #[test]
    fn validate_rejects_mentions_links_and_markup() {
        for text in [
            "@everyone",
            "<@123456789>",
            "<#1>",
            "http://x.y",
            "**粗體**",
            "火鍋🍲",
            "a|b",
            "`code`",
        ] {
            assert_eq!(
                validate_food(text),
                Err(FoodRejection::UnsafeCharacter),
                "{text}"
            );
        }
    }

    #[test]
    fn validate_rejects_invisible_and_combining_characters() {
        for text in [
            "\u{3164}",
            "火\u{200B}鍋",
            "a\u{0345}\u{0363}",
            "\u{05D0}\u{05D1}",
            "火\u{202E}鍋",
        ] {
            assert_eq!(
                validate_food(text),
                Err(FoodRejection::UnsafeCharacter),
                "{text:?}"
            );
        }
    }

    #[test]
    fn validate_rejects_non_food() {
        for text in [
            "藥",
            "感冒藥",
            "屎",
            "醋",
            "土",
            "什麼藥",
            "哪裡",
            "很飽",
            "這個",
            "多少",
            "幾個",
            "到底",
            "還要",
            "先",
            "得下",
            "好的",
            "屁",
            "多一點",
            "a",
            "1",
        ] {
            assert_eq!(validate_food(text), Err(FoodRejection::NotFood), "{text}");
        }
    }

    #[test]
    fn validate_checks_length_boundaries() {
        let longest = "肉".repeat(MAX_FOOD_CHARS);
        assert_eq!(validate_food(&longest), Ok(()));
        let too_long = "肉".repeat(MAX_FOOD_CHARS + 1);
        assert_eq!(validate_food(&too_long), Err(FoodRejection::TooLong));
        assert_eq!(validate_food(""), Err(FoodRejection::Empty));
        assert_eq!(validate_food("什麼"), Err(FoodRejection::Generic));
    }

    #[test]
    fn fold_ignores_case_and_width() {
        assert_eq!(fold("ＩＫＥＡ肉丸"), "ikea肉丸");
        assert_eq!(fold("IKEA"), "ikea");
        assert_eq!(fold("８５度Ｃ"), "85度c");
        assert_eq!(fold(""), "");
    }

    #[test]
    fn safe_food_text_checks_characters_and_length() {
        assert!(is_safe_food_text("那家牛肉麵", 16));
        assert!(is_safe_food_text("牛", 1));
        assert!(!is_safe_food_text("", 16));
        assert!(!is_safe_food_text("牛肉", 1));
        assert!(!is_safe_food_text("巷口 牛肉麵", 16));
        assert!(!is_safe_food_text("@here", 16));
    }

    #[test]
    fn looks_like_food_needs_a_dish_hint() {
        assert!(looks_like_food("火鍋"));
        assert!(looks_like_food("麥當勞"));
        assert!(!looks_like_food("看電影"));
        assert!(!looks_like_food("晴天"));
        assert!(!looks_like_food(""));
        for name in ["全家", "韓式", "韓式料理", "7-11", "必勝客", "吃到飽"] {
            assert!(looks_like_food(name), "{name}");
        }
        for text in ["全家出門", "泰式按摩", "外面在下雨", "要排隊", "面對面取"]
        {
            assert!(!looks_like_food(text), "{text}");
        }
        assert!(looks_like_food("外面的牛肉麵"));
    }

    #[test]
    fn latin_names_need_a_letter_and_no_reaction() {
        for name in ["KFC", "PizzaHut", "M&M", "7-Eleven", "ＫＦＣ"] {
            assert!(is_latin_name(name), "{name}");
        }
        for text in ["", "18", "A", "XD", "QQ", "MOS漢堡", "@here", "<@1>"] {
            assert!(!is_latin_name(text), "{text}");
        }
    }

    #[test]
    fn known_names_may_begin_with_a_person() {
        assert!(starts_with_known_name("我家牛排"));
        assert!(starts_with_known_name("大家樂"));
        assert!(!starts_with_known_name("我家附近"));
        assert!(!starts_with_known_name(""));
    }

    #[test]
    fn parse_options_splits_and_dedupes() {
        assert_eq!(
            parse_options("火鍋還是拉麵"),
            Ok(strings(&["火鍋", "拉麵"]))
        );
        assert_eq!(
            parse_options("火鍋 拉麵、壽司/火鍋"),
            Ok(strings(&["火鍋", "拉麵", "壽司"]))
        );
        assert_eq!(
            parse_options("火鍋還是吃拉麵呢"),
            Ok(strings(&["火鍋", "拉麵"]))
        );
        assert_eq!(
            parse_options("要吃火鍋還是要吃拉麵"),
            Ok(strings(&["火鍋", "拉麵"]))
        );
    }

    #[test]
    fn parse_options_drops_generic_and_declining_parts() {
        assert_eq!(parse_options("火鍋還是什麼"), Ok(strings(&["火鍋"])));
        assert_eq!(parse_options("火鍋還是不要"), Ok(strings(&["火鍋"])));
        assert_eq!(parse_options("火鍋或隨便"), Ok(strings(&["火鍋"])));
        assert_eq!(parse_options(""), Ok(vec![]));
    }

    #[test]
    fn clean_keeps_names_that_begin_with_a_cut_word() {
        assert_eq!(cleaned("我家牛排"), "我家牛排");
        assert_eq!(cleaned("吃我家牛排好了"), "我家牛排");
        assert_eq!(cleaned("我家牛排但是好貴"), "我家牛排");
        assert_eq!(cleaned("火鍋我家附近有一間"), "火鍋");
        assert!(clean_food("我不知道").cut);
    }

    #[test]
    fn parse_options_keeps_names_that_begin_like_a_comment() {
        for (first, second) in [
            ("麥當勞", "超商"),
            ("火鍋", "好市多"),
            ("火鍋", "我家牛排"),
            ("飯", "麵"),
        ] {
            assert_eq!(
                parse_options(&format!("{first}還是{second}呢")),
                Ok(strings(&[first, second]))
            );
            assert_eq!(
                parse_options(&format!("{second}還是{first}呢")),
                Ok(strings(&[second, first]))
            );
        }
        assert_eq!(
            parse_options("火鍋好還是拉麵好"),
            Ok(strings(&["火鍋", "拉麵"]))
        );
    }

    #[test]
    fn parse_options_stops_at_a_comment() {
        for text in [
            "火鍋但是不知道去台北還是新竹",
            "火鍋真的還是太貴",
            "火鍋我還是覺得好貴",
            "火鍋還是我覺得好貴",
            "火鍋還是很貴",
            "火鍋還是超貴",
            "火鍋還是好餓",
        ] {
            assert_eq!(parse_options(text), Ok(strings(&["火鍋"])), "{text}");
        }
    }

    #[test]
    fn clean_phrase_flags_the_whole_phrase() {
        let phrase = clean_phrase("麥當勞還是超商嗎");
        assert_eq!(phrase.parts, strings(&["麥當勞", "超商"]));
        assert!(phrase.question && !phrase.completed && !phrase.cut);
        assert!(clean_phrase("火鍋了沒").completed);
        assert!(!clean_phrase("火鍋還是算了").completed);
        assert!(clean_phrase("很飽").cut);
        assert_eq!(clean_phrase(""), Phrase::default());
    }

    #[test]
    fn reactions_are_dropped_only_after_an_open_question() {
        for text in ["什麼😂", "什麼<@1>", "什麼XD", "什麼哈哈", "什麼好呢=="] {
            let kept = without_reaction(text);
            assert_eq!(generic_kind(&cleaned(kept)), Some(Generic::Question));
        }
        for text in [
            "火鍋🍲",
            "什麼藥😂",
            "什麼都好",
            "什麼」",
            "什麼、火鍋",
            "什麼",
            "",
        ] {
            assert_eq!(without_reaction(text), text);
        }
    }

    #[test]
    fn particles_are_told_apart_from_words() {
        for word in ["啊", "好嗎", "了沒", "好不好啦"] {
            assert!(is_particles(word), "{word}");
        }
        for word in ["好冷", "要", "拉麵", "QQ"] {
            assert!(!is_particles(word), "{word}");
        }
    }

    #[test]
    fn typed_names_stay_as_they_are() {
        for name in [
            "我家牛排",
            "大家樂",
            "那家牛肉麵",
            "這一鍋",
            "不二家",
            "幾分甜",
            "正好鮮肉小籠湯包",
            "好多蛋三明治",
            "沙拉吧",
            "吃到飽",
        ] {
            assert_eq!(parse_typed_options(name), Ok(strings(&[name])), "{name}");
        }
        assert_eq!(
            parse_typed_options("我家牛排 貴族世家，西堤"),
            Ok(strings(&["我家牛排", "貴族世家", "西堤"]))
        );
        assert_eq!(parse_typed_options("飯 麵"), Ok(strings(&["飯", "麵"])));
    }

    #[test]
    fn typed_questions_and_repeats_are_tidied() {
        assert_eq!(parse_typed_options("火鍋好嗎？"), Ok(strings(&["火鍋"])));
        assert_eq!(
            parse_typed_options("吃火鍋還是要吃拉麵呢"),
            Ok(strings(&["火鍋", "拉麵"]))
        );
        assert_eq!(
            parse_typed_options("IKEA ikea ＩＫＥＡ"),
            Ok(strings(&["IKEA"]))
        );
        for text in ["", "  ", "什麼", "吃什麼？", "隨便", "飯"] {
            assert_eq!(parse_typed_options(text), Ok(vec![]), "{text}");
        }
    }

    #[test]
    fn typed_names_are_refused_with_the_part_and_the_reason() {
        let refused = |text: &str| {
            let refused = parse_typed_options(text).unwrap_err();
            (refused.name, refused.reason)
        };
        let long = "肉".repeat(MAX_FOOD_CHARS + 1);
        assert_eq!(
            refused(&format!("火鍋 {long}")),
            (long, FoodRejection::TooLong)
        );
        assert_eq!(
            refused("火鍋 晚餐吃什麼"),
            ("晚餐吃什麼".to_owned(), FoodRejection::NotFood)
        );
        // Unsafe text is never called too long, because that name is echoed.
        let mentions = "<@123456789012345678>".repeat(2);
        assert_eq!(refused(&mentions).1, FoodRejection::UnsafeCharacter);
        assert_eq!(refused("https:").1, FoodRejection::UnsafeCharacter);
    }

    #[test]
    fn parse_options_rejects_unsafe_parts() {
        assert_eq!(
            parse_options("火鍋還是@everyone"),
            Err(FoodRejection::UnsafeCharacter)
        );
        assert_eq!(parse_options("火鍋還是藥"), Err(FoodRejection::NotFood));
    }

    #[test]
    fn safe_display_text_blocks_markup() {
        assert!(is_safe_display_text("冰箱裡那盒不知道是什麼的東西", 32));
        assert!(!is_safe_display_text("", 32));
        assert!(!is_safe_display_text("@here", 32));
        assert!(!is_safe_display_text("https://example.com", 32));
        assert!(!is_safe_display_text("line\nbreak", 32));
        assert!(!is_safe_display_text("太長了", 2));
    }
}
