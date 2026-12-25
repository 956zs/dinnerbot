//! Turns a chat message into what the asker wants from the 8-ball.
//!
//! The parser works clause by clause and looks at every "吃" in a clause:
//! the words before it say whether this is a question ("要不要", "晚餐"),
//! and the words after it name the food, the options, or a question word.
//! Clauses end at punctuation, and at a space once the food is named. A list
//! of options may go on over several clauses: "吃火鍋，還是拉麵？".

use crate::meal::Meal;
use crate::text::{self, Generic, MAX_OPTIONS};

/// Messages longer than this are conversation, not a dinner question.
pub const MAX_MESSAGE_CHARS: usize = 120;

/// Longest dish that may follow a shop after a space: "Costco 熱狗". Longer
/// words are sentences that mention food: "KFC 附近新開的拉麵店".
const MAX_DISH_CHARS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// "晚餐吃什麼？": pick something.
    Recommend { meal: Option<Meal> },
    /// "要不要吃火鍋？": give a verdict on one food.
    Judge { food: String, meal: Option<Meal> },
    /// "火鍋還是拉麵？": pick one of the offered options.
    Choose {
        options: Vec<String>,
        meal: Option<Meal>,
    },
}

impl Intent {
    pub fn meal(&self) -> Option<Meal> {
        match self {
            Intent::Recommend { meal }
            | Intent::Judge { meal, .. }
            | Intent::Choose { meal, .. } => *meal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Recommend,
    Judge(String),
    Choose(Vec<String>),
}

impl Kind {
    fn into_intent(self, meal: Option<Meal>) -> Intent {
        match self {
            Kind::Recommend => Intent::Recommend { meal },
            Kind::Judge(food) => Intent::Judge { food, meal },
            Kind::Choose(options) => Intent::Choose { options, meal },
        }
    }
}

const CLAUSE_SEPARATORS: &[char] = &[
    '，', ',', '。', '.', '！', '!', '？', '?', '\n', '；', ';', '~', '～', '…', '：', ':',
];

/// Time words that mean the meal is in the past, so nobody is asking.
const PAST_MARKERS: &[&str] = &[
    "昨天",
    "昨晚",
    "前天",
    "上次",
    "上週",
    "上禮拜",
    "上星期",
    "剛剛",
    "剛才",
];

/// Words right before 吃 that make it a description, not a question:
/// "你在吃什麼" (progressive), "好吃", "難吃", "小吃", "你平常都吃什麼" (habit).
const NON_QUESTION_BEFORE: &[&str] = &["在", "好", "難", "小", "常", "都"];

/// Words right after 吃 that mean the eating is done or is about capacity.
#[rustfmt::skip]
const NON_QUESTION_AFTER: &[&str] = &[
    "了", "過", "飽", "完", "掉", "到了", "下去", "下肚", "得", "光", "不下", "不完", "不飽",
];

/// "要不要吃X" style questions always ask for a verdict.
const CHOICE_QUESTIONS: &[&str] = &["要不要", "該不該", "能不能", "可不可以", "會不會"];

/// Negations: "不要吃火鍋", "我不吃早餐" are statements, not questions.
#[rustfmt::skip]
const NEGATIONS: &[&str] = &["不要", "不想", "不能", "不該", "不會", "沒有", "不", "沒", "別"];

/// Modal verbs that turn "吃X" into something worth a verdict.
const MODALS: &[&str] = &["可以", "應該", "該", "要", "不如", "乾脆", "還是", "就"];

/// Words that name a meal. Only these anchor a choice without 吃.
#[rustfmt::skip]
const MEAL_WORDS: &[&str] = &[
    "早午餐", "早餐", "早飯", "午餐", "午飯", "中餐", "晚餐", "晚飯", "宵夜", "消夜", "今晚",
];

/// Words for a day or moment that may come before a meal word.
#[rustfmt::skip]
const DAY_WORDS: &[&str] = &[
    "早上", "中午", "晚上", "今天", "明天", "等等", "等一下", "待會兒", "待會", "晚點", "現在",
];

/// Helper verbs that may sit between a time word and 吃: "晚餐要吃".
#[rustfmt::skip]
const HELPER_VERBS: &[&str] = &["應該", "可以", "打算", "要", "就", "來", "該", "想", "會"];

#[rustfmt::skip]
const PRONOUNS: &[&str] = &[
    "你們", "妳們", "我們", "他們", "大家", "你", "妳", "我", "他", "她", "那就", "那", "所以",
];

/// Eaters the bot has no say about: "狗可以吃巧克力嗎", "誰要吃火鍋".
#[rustfmt::skip]
const OTHER_EATERS: &[&str] = &[
    "誰", "狗狗", "貓貓", "貓咪", "狗", "貓", "牠", "寵物", "兔子", "倉鼠", "鸚鵡",
];

/// Children get suggestions, "帶小孩吃什麼", but no verdict on one food:
/// "寶寶可以吃蜂蜜嗎".
const CHILDREN: &[&str] = &["寶寶", "嬰兒", "小孩", "小孩子", "小朋友"];

/// Words besides verbs and time words that may stand between an eater and 吃.
#[rustfmt::skip]
const EATER_ADVERBS: &[&str] = &[
    "真的", "到底", "平常", "一天", "是不是", "什麼時候", "幾個月", "幾歲", "多大", "也", "還", "都", "不",
];

/// Something at hand, so "這個要不要吃" is not about what to eat next.
const THINGS_AT_HAND: &[&str] = &["這", "那個", "它"];

/// Parses a message. Returns `None` when the message is not a food question.
pub fn parse(content: &str) -> Option<Intent> {
    // Links make the message about something else, and must never be echoed.
    if content.chars().count() > MAX_MESSAGE_CHARS || content.contains("://") {
        return None;
    }

    let clauses = split_clauses(content);
    // What is safe during a pregnancy (孕婦, 懷孕) is no question for an 8-ball.
    let is_pregnancy = content.contains('孕');
    let (kind, meal) = (0..clauses.len()).find_map(|index| {
        join_options(&clauses[index..])
            .and_then(|list| parse_clause(&list))
            .filter(|(kind, _)| matches!(kind, Kind::Choose(_)))
            .or_else(|| parse_clause(&clauses[index]))
            .filter(|(kind, _)| !(is_pregnancy && matches!(kind, Kind::Judge(_))))
    })?;
    Some(kind.into_intent(meal.or_else(|| Meal::detect(content))))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Clause {
    text: String,
    /// The clause ended with a question mark.
    asked: bool,
}

fn split_clauses(content: &str) -> Vec<Clause> {
    let mut clauses = Vec::new();
    for piece in content.split_inclusive(CLAUSE_SEPARATORS) {
        let asked = piece.ends_with(['?', '？']);
        let words: Vec<&str> = piece
            .trim_end_matches(CLAUSE_SEPARATORS)
            .split_whitespace()
            .collect();
        let mut text = String::new();
        for (index, word) in words.iter().enumerate() {
            if names_what_to_eat(&text) && !continues(&text, &words[index..]) {
                clauses.push(Clause {
                    text: std::mem::take(&mut text),
                    asked: false,
                });
            }
            text.push_str(word);
        }
        if !text.is_empty() {
            clauses.push(Clause { text, asked });
        }
    }
    clauses
}

/// True when the text could be a whole question, so that the next word may
/// be a new thought: "晚餐吃什麼 有人要一起嗎".
fn names_what_to_eat(text: &str) -> bool {
    match text.rsplit_once('吃') {
        Some((_, after)) => !after.is_empty(),
        None => text::has_option_separator(text),
    }
}

/// True when the next words still belong to what stands before the space.
fn continues(text: &str, words: &[&str]) -> bool {
    let word = words[0];
    let is_latin = |c: char| c.is_ascii_alphanumeric();
    let is_open = text.rsplit_once('吃').is_some_and(|(_, after)| {
        text::generic_kind(&text::clean_food(after).text) == Some(Generic::Question)
    });
    text::ends_with_separator(text)
        || text::starts_with_separator(word)
        || text::is_particles(word)
        // "Pizza Hut", "MOS 漢堡", "韓式 炸雞" and "巷口的 牛肉麵", but not
        // "KFC XD" or "KFC 七點集合".
        || (text.ends_with(|c: char| is_latin(c) || c == '式' || c == '的')
            && ((word.starts_with(is_latin) && !text::starts_with_reaction(word))
                || starts_with_dish(word)))
        // "吃什麼 都好" is no question, and "吃火鍋 拉麵 哪個好" none about 火鍋.
        || (is_open && word.starts_with('都'))
        || (!is_open
            && !text::has_option_separator(text)
            && words
                .iter()
                .take_while(|word| !word.contains('吃'))
                .any(|word| word.starts_with('哪')))
}

/// True for "漢堡" and "漢堡還是", but not for "一起吃便當" or "順便買便當".
fn starts_with_dish(word: &str) -> bool {
    text::split_options(word).first().is_some_and(|part| {
        plain_food(part).is_some_and(|food| {
            part.starts_with(&food)
                && food.chars().count() <= MAX_DISH_CHARS
                && !food.contains('買')
                && text::looks_like_food(&food)
                && text::validate_food(&food).is_ok()
        })
    })
}

/// Joins the first clause with those that go on listing options:
/// "晚餐吃火鍋，還是拉麵", "晚餐吃火鍋，拉麵，或是壽司".
fn join_options(clauses: &[Clause]) -> Option<Clause> {
    let (first, rest) = clauses.split_first()?;
    let mut text = first.text.clone();
    let mut joined = None;
    for clause in rest.iter().take_while(|clause| lists_foods(&clause.text)) {
        text.push('，');
        text.push_str(&clause.text);
        if text::has_option_separator(&clause.text) {
            joined = Some(Clause {
                text: text.clone(),
                asked: clause.asked,
            });
        }
    }
    joined
}

/// True for "拉麵" and "還是拉麵", but not for "還是下次再說" or "今天好冷".
fn lists_foods(clause: &str) -> bool {
    text::split_options(clause)
        .iter()
        .enumerate()
        .all(|(index, part)| {
            plain_food(part).is_some_and(|food| {
                food.is_empty()
                    || text::looks_like_food(&food)
                    || text::is_latin_name(&food)
                    // Only the first part has no separator in front of it.
                    || (index > 0 && is_offered(part, &food))
            })
        })
}

/// The food in a part that says nothing else, so not "你想吃別的" or
/// "牛肉我買好了". Empty when there are only particles.
fn plain_food(part: &str) -> Option<String> {
    let cleaned = text::clean_food(part);
    let food = cleaned.text;
    let is_plain = !cleaned.cut
        && !food.replace("吃到飽", "").contains('吃')
        && (strip_subject(&food) == food || text::starts_with_known_name(&food));
    is_plain.then_some(food)
}

/// True when 吃 introduces the food, so that it needs no hint: "要吃西堤",
/// but not "吃完再說" or "想吃別的".
fn is_offered(part: &str, food: &str) -> bool {
    part.contains('吃')
        && text::validate_food(food).is_ok()
        && !starts_with_any(food, NON_QUESTION_AFTER)
        && !ends_with_any(food, &["別的", "其他", "其他的"])
}

/// Returns the question in a clause and the meal it names, if any.
fn parse_clause(clause: &Clause) -> Option<(Kind, Option<Meal>)> {
    let text = clause.text.replace("去吃", "吃").replace("來吃", "吃");
    if PAST_MARKERS.iter().any(|marker| text.contains(marker)) {
        return None;
    }

    text.match_indices('吃')
        .find_map(|(index, eat)| {
            let before = &text[..index];
            let kind = parse_eat(before, &text[index + eat.len()..], clause.asked)
                .filter(|kind| !is_about_others(before, kind))?;
            // "今晚宵夜吃什麼" is about 宵夜, not about the evening.
            Some((kind, Meal::named(before).or_else(|| Meal::detect(&text))))
        })
        .or_else(|| parse_meal_choice(&text))
}

/// Interprets one "吃" given the text before and after it.
fn parse_eat(before: &str, after: &str, asked: bool) -> Option<Kind> {
    // "在" is progressive, except at the end of "現在".
    let describes = ends_with_any(before, NON_QUESTION_BEFORE) && !ends_with_any(before, DAY_WORDS);
    if describes || starts_with_any(after, NON_QUESTION_AFTER) {
        return None;
    }

    // "吃不吃火鍋" or "火鍋吃不吃".
    if let Some(rest) = after.strip_prefix("不吃") {
        // "你愛吃不吃" is a shrug.
        if starts_with_any(rest, NON_QUESTION_AFTER) || before.ends_with('愛') {
            return None;
        }
        let target = if rest.is_empty() {
            strip_subject(before)
        } else {
            rest
        };
        return verdict(text::parse_options(target).ok()?);
    }

    if is_negated(before) {
        return None;
    }

    let phrase = text::clean_phrase(text::without_reaction(after));
    if phrase.completed {
        return None;
    }

    let is_open = |part: &String| text::generic_kind(part) == Some(Generic::Question);
    match phrase.parts.as_slice() {
        // Nothing after it. But "吃很飽" only looks empty because the comment
        // was cut off.
        [] => (!phrase.cut && asks_for_a_meal(before, asked || phrase.question))
            .then_some(Kind::Recommend),
        [part] if is_open(part) => Some(Kind::Recommend),
        // "要不要吃飯" and "吃飯嗎" ask; "我要去吃飯" does not.
        [part] if text::is_generic(part) => {
            let asks = ends_with_any(before, CHOICE_QUESTIONS) || asked || phrase.question;
            asks.then_some(Kind::Recommend)
        }
        // "吃什麼，火鍋還是拉麵" asks as well.
        parts => {
            let question = asked || phrase.question || parts.iter().any(is_open);
            (asks_for_verdict(before) || (before.is_empty() && question))
                .then(|| phrase.options().ok())
                .flatten()
                .and_then(verdict)
        }
    }
}

/// True when the eater named before 吃 is not someone to answer for.
fn is_about_others(before: &str, kind: &Kind) -> bool {
    let verbs = [CHOICE_QUESTIONS, MODALS, HELPER_VERBS, EATER_ADVERBS];
    let times = [DAY_WORDS, MEAL_WORDS];
    let subject = strip_suffixes(before, &[&verbs[..], &times[..]].concat());
    if matches!(kind, Kind::Judge(_)) {
        return ends_with_any(subject, OTHER_EATERS) || ends_with_any(subject, CHILDREN);
    }
    // A time word may start a new thought: "剛遛完狗 晚餐吃什麼" is for people,
    // "我家的狗晚餐吃什麼" is not.
    ends_with_any(strip_suffixes(before, &verbs), OTHER_EATERS)
        || strip_suffix_any(subject, OTHER_EATERS).is_some_and(|owner| {
            strip_subject(owner)
                .trim_matches(['家', '裡', '的', '這', '隻', '小'])
                .is_empty()
        })
}

/// True when 吃 with nothing after it still asks what to eat: "要不要吃？",
/// "今天要吃嗎". Without a day or a meal, "可以吃嗎" is about something at hand.
fn asks_for_a_meal(before: &str, question: bool) -> bool {
    if let Some(rest) = strip_suffix_any(before, &["要不要", "該不該"]) {
        return !THINGS_AT_HAND.iter().any(|thing| rest.contains(thing));
    }
    let names_a_time = MEAL_WORDS
        .iter()
        .chain(DAY_WORDS)
        .any(|word| before.contains(word));
    question && names_a_time && strip_subject(before).is_empty()
}

/// "晚餐火鍋還是拉麵": a choice question without 吃. It needs a meal word up
/// front and at least one option that looks like a dish, so "今天下雨還是晴天"
/// stays quiet.
fn parse_meal_choice(text: &str) -> Option<(Kind, Option<Meal>)> {
    if !text::has_option_separator(text) {
        return None;
    }

    let mut rest = strip_prefix_any(text, PRONOUNS);
    let mut names_a_meal = false;
    while let Some((word, after)) = DAY_WORDS
        .iter()
        .chain(MEAL_WORDS)
        .find_map(|word| Some((word, rest.strip_prefix(word)?)))
        // "今晚早餐店還是超商" and "今晚中餐還是火鍋" offer these as options.
        .filter(|(_, after)| !starts_with_any(after, &["店", "還是", "或"]))
    {
        names_a_meal |= MEAL_WORDS.contains(word);
        rest = after;
    }
    if !names_a_meal {
        return None;
    }

    let subject = &text[..text.len() - rest.len()];
    let rest = strip_prefix_any(rest, HELPER_VERBS);
    match verdict(text::parse_options(rest).ok()?)? {
        Kind::Choose(options) if options.iter().any(|option| text::looks_like_food(option)) => {
            // "今晚宵夜" is about 宵夜, not about the evening.
            let meal = Meal::named(subject).or_else(|| Meal::detect(text));
            Some((Kind::Choose(options), meal))
        }
        _ => None,
    }
}

/// Builds a verdict for one food, or a choice for several.
fn verdict(mut options: Vec<String>) -> Option<Kind> {
    match options.len() {
        0 => None,
        1 => options.pop().map(Kind::Judge),
        count if count <= MAX_OPTIONS => Some(Kind::Choose(options)),
        _ => None,
    }
}

fn is_negated(before: &str) -> bool {
    !ends_with_any(before, CHOICE_QUESTIONS) && ends_with_any(before, NEGATIONS)
}

/// True when the words before 吃 make this a question about one food.
fn asks_for_verdict(before: &str) -> bool {
    if ends_with_any(before, CHOICE_QUESTIONS) {
        return true;
    }
    if is_negated(before) {
        return false;
    }
    if ends_with_any(before, MODALS) {
        return true;
    }
    let trimmed = strip_suffix_any(before, HELPER_VERBS).unwrap_or(before);
    ends_with_any(trimmed, MEAL_WORDS) || ends_with_any(trimmed, DAY_WORDS)
}

/// Removes leading pronouns, time words and helper verbs: "你今天火鍋" -> "火鍋".
fn strip_subject(text: &str) -> &str {
    let mut rest = text;
    loop {
        let next = strip_prefix_any(rest, PRONOUNS);
        let next = strip_prefix_any(next, DAY_WORDS);
        let next = strip_prefix_any(next, MEAL_WORDS);
        let next = strip_prefix_any(next, HELPER_VERBS);
        if next.len() == rest.len() {
            return rest;
        }
        rest = next;
    }
}

fn strip_prefix_any<'a>(text: &'a str, prefixes: &[&str]) -> &'a str {
    prefixes
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text)
}

/// Removes words from the lists until none of them is at the end.
fn strip_suffixes<'a>(text: &'a str, lists: &[&[&str]]) -> &'a str {
    let mut rest = text;
    while let Some(shorter) = lists.iter().find_map(|words| strip_suffix_any(rest, words)) {
        rest = shorter;
    }
    rest
}

fn strip_suffix_any<'a>(text: &'a str, suffixes: &[&str]) -> Option<&'a str> {
    suffixes.iter().find_map(|suffix| text.strip_suffix(suffix))
}

fn ends_with_any(text: &str, suffixes: &[&str]) -> bool {
    suffixes.iter().any(|suffix| text.ends_with(suffix))
}

fn starts_with_any(text: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| text.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judge(food: &str, meal: Option<Meal>) -> Option<Intent> {
        Some(Intent::Judge {
            food: food.to_owned(),
            meal,
        })
    }

    fn choose(options: &[&str], meal: Option<Meal>) -> Option<Intent> {
        Some(Intent::Choose {
            options: options.iter().map(|option| (*option).to_owned()).collect(),
            meal,
        })
    }

    fn recommend(meal: Option<Meal>) -> Option<Intent> {
        Some(Intent::Recommend { meal })
    }

    #[test]
    fn open_questions_ask_for_a_recommendation() {
        assert_eq!(parse("晚餐吃什麼？"), recommend(Some(Meal::Dinner)));
        assert_eq!(parse("吃什麼"), recommend(None));
        assert_eq!(parse("今天吃啥"), recommend(None));
        assert_eq!(parse("宵夜要吃啥好呢"), recommend(Some(Meal::LateNight)));
        assert_eq!(parse("中午吃什麼比較好"), recommend(Some(Meal::Lunch)));
        assert_eq!(parse("大家晚餐吃什麼呢"), recommend(Some(Meal::Dinner)));
        assert_eq!(parse("要不要吃點東西"), recommend(None));
    }

    #[test]
    fn keeps_the_original_bots_test_cases() {
        assert_eq!(
            parse("好吧說實話我現在其實沒有食慾只是我覺得應該吃些什麼"),
            recommend(None)
        );
        assert_eq!(parse("我覺得應該吃些什麼"), recommend(None));
        assert_eq!(parse("要不要吃火鍋？"), judge("火鍋", None));
        assert_eq!(parse("晚餐吃 拉麵 啊？"), judge("拉麵", Some(Meal::Dinner)));
    }

    #[test]
    fn named_foods_get_a_verdict() {
        assert_eq!(parse("要不要吃個火鍋"), judge("火鍋", None));
        assert_eq!(parse("要不要去吃麥當勞"), judge("麥當勞", None));
        assert_eq!(
            parse("我晚餐吃麥當勞好了"),
            judge("麥當勞", Some(Meal::Dinner))
        );
        assert_eq!(parse("今天吃火鍋嗎"), judge("火鍋", None));
        assert_eq!(parse("吃不吃火鍋"), judge("火鍋", None));
        assert_eq!(parse("你火鍋吃不吃"), judge("火鍋", None));
        assert_eq!(parse("可以吃炸雞嗎"), judge("炸雞", None));
        assert_eq!(parse("吃拉麵？"), judge("拉麵", None));
        assert_eq!(parse("晚餐想吃牛肉麵"), judge("牛肉麵", Some(Meal::Dinner)));
    }

    #[test]
    fn choice_questions_offer_options() {
        assert_eq!(
            parse("要不要吃火鍋還是拉麵"),
            choose(&["火鍋", "拉麵"], None)
        );
        assert_eq!(
            parse("宵夜吃鹽酥雞還是滷味或臭豆腐"),
            choose(&["鹽酥雞", "滷味", "臭豆腐"], Some(Meal::LateNight))
        );
        assert_eq!(
            parse("晚餐火鍋還是拉麵？"),
            choose(&["火鍋", "拉麵"], Some(Meal::Dinner))
        );
        assert_eq!(parse("要不要吃火鍋還是火鍋"), judge("火鍋", None));
    }

    #[test]
    fn trailing_chatter_is_not_part_of_the_food() {
        assert_eq!(parse("我不知道該吃什麼但我想要大便"), recommend(None));
        assert_eq!(parse("要不要吃火鍋，好冷喔"), judge("火鍋", None));
    }

    #[test]
    fn past_and_progressive_questions_are_ignored() {
        assert_eq!(parse("你晚餐吃了沒"), None);
        assert_eq!(parse("今天吃飯了嗎"), None);
        assert_eq!(parse("吃過了"), None);
        assert_eq!(parse("昨天晚餐吃什麼"), None);
        assert_eq!(parse("你在吃什麼藥"), None);
        assert_eq!(parse("你在吃什麼"), None);
    }

    #[test]
    fn later_clauses_still_count() {
        assert_eq!(parse("昨天吃火鍋，今天吃什麼"), recommend(None));
    }

    #[test]
    fn non_food_is_ignored() {
        assert_eq!(parse("該吃藥了"), None);
        assert_eq!(parse("要不要吃藥"), None);
        assert_eq!(parse("你要不要吃屎"), None);
        assert_eq!(parse("我又在吃醋"), None);
        assert_eq!(parse("月底要吃土"), None);
    }

    #[test]
    fn mentions_and_markup_are_never_echoed() {
        assert_eq!(parse("要不要吃@everyone"), None);
        assert_eq!(parse("要不要吃<@123456789>"), None);
        assert_eq!(parse("要不要吃火鍋還是@here"), None);
        assert_eq!(parse("要不要吃**火鍋**"), None);
        assert_eq!(parse("要不要吃https://example.com"), None);
    }

    #[test]
    fn statements_and_small_talk_are_ignored() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("今天天氣真好"), None);
        assert_eq!(parse("我想吃火鍋"), None);
        assert_eq!(parse("不要吃火鍋"), None);
        assert_eq!(parse("這家好吃嗎"), None);
        assert_eq!(parse("夜市小吃好多"), None);
        assert_eq!(parse("吃不下了"), None);
        assert_eq!(parse("吃什麼都好"), None);
        assert_eq!(parse("火鍋還是拉麵"), None);
    }

    /// Inputs from the code review that used to trigger wrongly.
    #[test]
    fn review_regressions_stay_quiet() {
        for message in [
            // Meal words in statements and negations.
            "我先去吃飯",
            "大家吃飯囉",
            "回家吃飯",
            "吃飯吧",
            "我不想吃飯",
            "我不吃早餐",
            "減肥不吃晚餐",
            "不要吃東西",
            "我不想吃什麼",
            // Choices without 吃 that are not about food.
            "今天下雨還是晴天",
            "晚上看電影還是打球",
            "今天湖人vs勇士",
            "你們今天要去還是不去",
            "晚餐看電影還是打球",
            // Comments and adverbs mistaken for food.
            "今天吃很飽",
            "你到底吃不吃",
            "你還要吃不吃",
            "你先吃不吃",
            "吃不吃得下",
            "要吃這個嗎",
            "要吃多少",
            "要吃幾個",
            "要不要吃一頓好的",
            // Invisible filler as the whole food.
            "要不要吃\u{3164}",
            // Second review pass.
            "我要去吃飯",
            "每天都要吃早餐",
            "你平常都吃什麼",
            "應該吃多一點",
            "要不要吃屁",
            "要不要吃a.b.c",
        ] {
            assert_eq!(parse(message), None, "{message}");
        }
    }

    #[test]
    fn review_regressions_answer_correctly() {
        assert_eq!(parse("晚餐吃牛排很開心"), judge("牛排", Some(Meal::Dinner)));
        assert_eq!(
            parse("今天中午吃便當很好吃"),
            judge("便當", Some(Meal::Lunch))
        );
        assert_eq!(
            parse("要吃火鍋還是要吃拉麵"),
            choose(&["火鍋", "拉麵"], None)
        );
        assert_eq!(parse("要不要吃火鍋還是不要"), judge("火鍋", None));
        assert_eq!(parse("現在吃什麼"), recommend(None));
        assert_eq!(parse("那現在吃什麼"), recommend(None));
        assert_eq!(parse("現在吃火鍋好嗎"), judge("火鍋", None));
        assert_eq!(parse("要不要吃下午茶"), judge("下午茶", None));
        assert_eq!(parse("要不要吃到飽"), judge("吃到飽", None));
        assert_eq!(parse("要不要吃飯"), recommend(None));
        assert_eq!(parse("今天要吃飯嗎"), recommend(None));
        assert_eq!(parse("晚餐吃火鍋好開心"), judge("火鍋", Some(Meal::Dinner)));
        assert_eq!(parse("吃飯嗎？"), recommend(None));
        assert_eq!(
            parse("今天晚餐火鍋還是拉麵"),
            choose(&["火鍋", "拉麵"], Some(Meal::Dinner))
        );
        assert_eq!(
            parse("今晚火鍋還是燒烤"),
            choose(&["火鍋", "燒烤"], Some(Meal::Dinner))
        );
    }

    #[test]
    fn options_count_in_any_order() {
        for (first, second) in [
            ("麥當勞", "超商"),
            ("火鍋", "好市多"),
            ("火鍋", "我家牛排"),
            ("飯", "麵"),
        ] {
            for (first, second) in [(first, second), (second, first)] {
                assert_eq!(
                    parse(&format!("晚餐吃{first}還是{second}")),
                    choose(&[first, second], Some(Meal::Dinner))
                );
            }
        }
        assert_eq!(
            parse("晚餐火鍋還是超商"),
            choose(&["火鍋", "超商"], Some(Meal::Dinner))
        );
        assert_eq!(
            parse("晚餐吃火鍋好還是拉麵好"),
            choose(&["火鍋", "拉麵"], Some(Meal::Dinner))
        );
        for message in [
            "要不要吃火鍋還是算了",
            "要不要吃火鍋還是下次再說",
            "要不要吃火鍋 還是好餓",
            "要不要吃火鍋但是不知道去台北還是新竹",
        ] {
            assert_eq!(parse(message), judge("火鍋", None), "{message}");
        }
    }

    #[test]
    fn a_list_of_options_may_span_clauses() {
        let dinner = Some(Meal::Dinner);
        for message in [
            "晚餐要吃火鍋，還是拉麵？",
            "晚餐要吃火鍋，還是要吃拉麵？",
            "晚餐吃火鍋？還是拉麵？",
            "晚餐吃火鍋 還是 拉麵 七點集合",
            "晚餐火鍋，還是拉麵",
            "晚餐吃什麼，火鍋還是拉麵？",
            "好累喔，晚餐火鍋還是拉麵",
        ] {
            assert_eq!(
                parse(message),
                choose(&["火鍋", "拉麵"], dinner),
                "{message}"
            );
        }
        for message in [
            "晚餐吃火鍋，拉麵還是壽司",
            "晚餐吃火鍋，拉麵，還是壽司",
            "晚餐吃火鍋，還是拉麵，或是壽司",
            "晚餐吃火鍋 拉麵 還是 壽司",
        ] {
            assert_eq!(
                parse(message),
                choose(&["火鍋", "拉麵", "壽司"], dinner),
                "{message}"
            );
        }
        for (message, options) in [
            ("晚餐要吃火鍋，還是 KFC？", ["火鍋", "KFC"]),
            ("晚餐要吃火鍋，還是要吃KFC？", ["火鍋", "KFC"]),
            ("晚餐吃火鍋，還是7-11", ["火鍋", "7-11"]),
            ("晚餐要吃麥當勞，還是要吃全家", ["麥當勞", "全家"]),
            ("晚餐吃義大利麵，還是必勝客", ["義大利麵", "必勝客"]),
            ("晚餐吃火鍋，還是韓式", ["火鍋", "韓式"]),
            ("晚餐吃火鍋，還是要吃西堤", ["火鍋", "西堤"]),
            ("晚餐吃火鍋，還是我家牛排", ["火鍋", "我家牛排"]),
            ("晚餐吃火鍋，還是吃到飽", ["火鍋", "吃到飽"]),
            ("晚餐要吃火鍋 還是要吃泰式？", ["火鍋", "泰式"]),
        ] {
            assert_eq!(parse(message), choose(&options, dinner), "{message}");
        }
        assert_eq!(
            parse("要吃麥當勞，還是要吃鼎泰豐？"),
            choose(&["麥當勞", "鼎泰豐"], None)
        );
        for message in [
            "晚餐吃火鍋，KFC，還是壽司",
            "晚餐吃火鍋，KFC還是壽司",
            "晚餐吃火鍋 KFC 還是 壽司",
        ] {
            assert_eq!(
                parse(message),
                choose(&["火鍋", "KFC", "壽司"], dinner),
                "{message}"
            );
        }
        // What follows is no option, so the first food keeps its verdict.
        for message in [
            "要不要吃火鍋，還是想吃別的",
            "要不要吃火鍋，還是吃完再說",
            "要不要吃火鍋，還是吃了再說",
            "要不要吃火鍋，還是不吃",
            "要不要吃火鍋，還是大家要吃KFC",
            "要不要吃火鍋，還是全家出門",
            "要不要吃火鍋，還是去外面",
            "要不要吃火鍋，還是18點",
            "要不要吃火鍋，還是18:00",
            "要不要吃火鍋，還是QQ",
            "要不要吃火鍋，想吃辣的，還是拉麵",
            "要不要吃火鍋，還是下次再說",
            "要不要吃火鍋，還是改天",
            "要不要吃火鍋，還是你想吃別的",
            "要不要吃火鍋，火鍋還是最棒的",
            "要不要吃火鍋，牛肉我買好了，還是你們要去超市",
            "要不要吃火鍋，好冷喔，還是拉麵",
        ] {
            assert_eq!(parse(message), judge("火鍋", None), "{message}");
        }
    }

    #[test]
    fn a_space_ends_the_question() {
        let dinner = Some(Meal::Dinner);
        for message in [
            "晚餐吃什麼 😂",
            "晚餐吃什麼😂",
            "晚餐吃什麼 <@123456789>",
            "晚餐吃什麼<@123456789>",
            "晚餐吃什麼 QQ",
            "晚餐吃什麼XD",
            "晚餐吃什麼 哈哈",
            "晚餐吃什麼 有人要一起嗎",
            "晚餐吃什麼 好呢",
            "今天 晚餐 要 吃 什麼 啊",
        ] {
            assert_eq!(parse(message), recommend(dinner), "{message}");
        }
        for message in [
            "要不要吃火鍋 七點集合",
            "要不要吃火鍋 今天超冷",
            "要不要吃火鍋 QQ",
            "要不要吃 火鍋 @everyone",
        ] {
            assert_eq!(parse(message), judge("火鍋", None), "{message}");
        }
        assert_eq!(parse("要不要吃 Pizza Hut"), judge("PizzaHut", None));
        assert_eq!(parse("要不要吃KFC XD"), judge("KFC", None));
        assert_eq!(parse("昨天吃火鍋 今天吃什麼"), recommend(None));
        for message in [
            "吃什麼藥",
            "吃什麼 都好",
            "我不想 吃什麼",
            "昨天 晚餐 吃什麼",
            "今天吃飯 了嗎",
            "要不要吃火鍋🍲",
            "晚餐吃火鍋 哪家好",
            "晚餐吃火鍋 拉麵 哪個好",
            "他說「晚餐吃什麼」",
        ] {
            assert_eq!(parse(message), None, "{message}");
        }
    }

    #[test]
    fn a_space_inside_a_name_does_not_end_it() {
        let dinner = Some(Meal::Dinner);
        for (message, options, meal) in [
            ("要不要吃 MOS 漢堡 還是 KFC", ["MOS漢堡", "KFC"], None),
            ("要不要吃 KFC 還是 MOS 漢堡", ["KFC", "MOS漢堡"], None),
            (
                "晚餐要吃 Costco 熱狗 還是 IKEA 肉丸",
                ["Costco熱狗", "IKEA肉丸"],
                dinner,
            ),
            ("晚餐 MOS 漢堡 還是 KFC", ["MOS漢堡", "KFC"], dinner),
            ("今天要吃 A5 和牛 還是 火鍋", ["A5和牛", "火鍋"], None),
        ] {
            assert_eq!(parse(message), choose(&options, meal), "{message}");
        }
        for (message, food) in [
            ("要不要吃 IKEA 肉丸", "IKEA肉丸"),
            ("要不要吃 IKEA 肉丸好不好", "IKEA肉丸"),
            ("要不要吃 韓式 炸雞", "韓式炸雞"),
            ("要不要吃 韓式 BBQ", "韓式BBQ"),
            ("要不要吃 巷口的 牛肉麵", "巷口的牛肉麵"),
            ("要不要吃 KFC 七點集合", "KFC"),
            ("要不要吃 KFC 有人要嗎", "KFC"),
            ("要不要吃 KFC 外面在下雨", "KFC"),
            ("要不要吃 KFC 要排隊嗎", "KFC"),
            ("要不要吃 KFC 便當我吃膩了", "KFC"),
            ("要不要吃 KFC 順便買便當", "KFC"),
            ("要不要吃 KFC 附近新開的拉麵店", "KFC"),
            ("要不要吃 7-11 泡菜燒肉飯糰", "7-11泡菜燒肉飯糰"),
            ("要不要吃 KFC 明天吃火鍋", "KFC"),
        ] {
            assert_eq!(parse(message), judge(food, None), "{message}");
        }
        assert_eq!(parse("晚餐吃 7-11 便當"), judge("7-11便當", dinner));
    }

    #[test]
    fn meals_with_children_get_suggestions() {
        for message in [
            "帶小孩吃什麼",
            "今天帶小孩要吃什麼",
            "小朋友今天吃什麼",
            "家裡有小孩可以吃什麼",
            "孕婦今天吃什麼",
        ] {
            assert_eq!(parse(message), recommend(None), "{message}");
        }
        let dinner = Some(Meal::Dinner);
        assert_eq!(parse("小孩晚餐吃什麼"), recommend(dinner));
        assert_eq!(parse("帶小孩出門要吃什麼"), recommend(None));
        assert_eq!(
            parse("帶小孩要吃火鍋還是壽司"),
            choose(&["火鍋", "壽司"], None)
        );
        assert_eq!(parse("帶小孩出門要吃火鍋嗎"), judge("火鍋", None));
        // An animal in an earlier thought is not the one who eats.
        for message in ["剛遛完狗 晚餐吃什麼", "好想養貓 今天晚餐吃什麼"] {
            assert_eq!(parse(message), recommend(dinner), "{message}");
        }
        assert_eq!(parse("剛遛完狗 今天吃什麼"), recommend(None));
    }

    #[test]
    fn talk_about_others_and_things_at_hand_stays_quiet() {
        for message in [
            "這個可以吃嗎？",
            "這個能不能吃",
            "這個要不要吃",
            "過期的牛奶還可以吃嗎",
            "可以吃嗎",
            "我等等吃",
            "我晚點吃",
            "我要吃",
            "我先洗澡晚點吃",
            "誰要吃",
            "誰要吃火鍋",
            "有人要吃嗎",
            "狗可以吃巧克力嗎",
            "我家狗今天可不可以吃葡萄",
            "貓可以吃洋蔥嗎？",
            "狗晚餐可以吃巧克力嗎",
            "狗也可以吃葡萄嗎",
            "狗真的可以吃葡萄嗎",
            "狗到底可不可以吃巧克力",
            "狗不可以吃巧克力嗎",
            "狗狗一天可以吃蘋果嗎",
            "狗可以吃什麼",
            "我家的狗晚餐吃什麼",
            "小狗今天要吃雞肉還是牛肉",
            "誰晚餐要吃火鍋",
            "寶寶可以吃蜂蜜嗎",
            "寶寶真的可以吃蜂蜜嗎",
            "寶寶幾個月可以吃蜂蜜",
            "小孩晚餐可以吃生魚片嗎",
            "孕婦可以吃生魚片嗎",
            "孕婦晚餐可以吃生魚片嗎",
            "懷孕的人可以吃生魚片嗎",
            "懷孕的時候可以吃生魚片嗎",
            "我懷孕了，可以吃生魚片嗎",
            "你愛吃不吃",
        ] {
            assert_eq!(parse(message), None, "{message}");
        }
        assert_eq!(parse("要不要吃？"), recommend(None));
        assert_eq!(parse("今天要吃嗎"), recommend(None));
        assert_eq!(parse("晚餐要不要吃"), recommend(Some(Meal::Dinner)));
        assert_eq!(
            parse("家裡的貓好吵 晚餐吃什麼"),
            recommend(Some(Meal::Dinner))
        );
        assert_eq!(
            parse("聚餐要吃火鍋還是燒肉"),
            choose(&["火鍋", "燒肉"], None)
        );
        assert_eq!(parse("下班要吃火鍋嗎"), judge("火鍋", None));
        assert_eq!(parse("我覺得應該吃火鍋"), judge("火鍋", None));
    }

    #[test]
    fn a_named_meal_beats_the_time_of_day() {
        for (message, meal) in [
            ("今晚宵夜吃什麼", Meal::LateNight),
            ("今天晚上宵夜吃什麼", Meal::LateNight),
            ("早上好 晚餐吃什麼", Meal::Dinner),
            ("中午沒吃 晚餐吃什麼", Meal::Dinner),
            ("中午吃什麼 晚餐再說", Meal::Lunch),
            ("晚餐，吃什麼", Meal::Dinner),
        ] {
            assert_eq!(parse(message), recommend(Some(meal)), "{message}");
        }
        for message in [
            "今晚宵夜鹽酥雞還是滷味",
            "今天晚上宵夜鹽酥雞還是滷味",
            "今晚宵夜，鹽酥雞還是滷味",
            "宵夜今天要鹽酥雞還是滷味",
        ] {
            assert_eq!(
                parse(message),
                choose(&["鹽酥雞", "滷味"], Some(Meal::LateNight)),
                "{message}"
            );
        }
        for (message, options) in [
            ("今晚早餐店還是超商", ["早餐店", "超商"]),
            ("今晚中餐還是火鍋", ["中餐", "火鍋"]),
            ("晚餐大家樂還是火鍋", ["大家樂", "火鍋"]),
            ("晚餐火鍋還是早餐店", ["火鍋", "早餐店"]),
        ] {
            assert_eq!(
                parse(message),
                choose(&options, Some(Meal::Dinner)),
                "{message}"
            );
        }
        for message in ["今天晚上看電影還是打球", "今晚泰式按摩還是看電影"] {
            assert_eq!(parse(message), None, "{message}");
        }
    }

    #[test]
    fn long_messages_are_ignored() {
        let long = format!("{}晚餐吃什麼", "啊".repeat(MAX_MESSAGE_CHARS));
        assert_eq!(parse(&long), None);
        let limit = format!("{}晚餐吃什麼", "啊".repeat(MAX_MESSAGE_CHARS - 5));
        assert_eq!(parse(&limit), recommend(Some(Meal::Dinner)));
    }

    #[test]
    fn too_many_options_are_ignored() {
        let options: Vec<String> = (0..=MAX_OPTIONS).map(|n| format!("菜{n}")).collect();
        assert_eq!(parse(&format!("要不要吃{}", options.join("還是"))), None);
    }

    #[test]
    fn long_food_names_are_ignored() {
        assert_eq!(
            parse(&format!(
                "要不要吃{}",
                "肉".repeat(text::MAX_FOOD_CHARS + 1)
            )),
            None
        );
    }

    #[test]
    fn split_clauses_tracks_question_marks() {
        assert_eq!(
            split_clauses("吃拉麵？好 啊"),
            vec![
                Clause {
                    text: "吃拉麵".to_owned(),
                    asked: true
                },
                Clause {
                    text: "好啊".to_owned(),
                    asked: false
                },
            ]
        );
        assert!(split_clauses("？？ ，").is_empty());
    }
}
