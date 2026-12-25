//! Running group votes on Discord. Votes live in memory; a restart ends them.
//!
//! Every update of a vote message takes the vote's `gate` before talking to
//! Discord, so updates arrive in order. A press that comes in after the vote
//! closed is answered with the stored result, so it can never hide it.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use poise::serenity_prelude as serenity;
use tracing::warn;

use super::buttons::{self, ButtonAction};
use super::{is_moderator, lock, BotState, Error};
use crate::rng::{RandomSource, SplitMix64};
use crate::vote::Vote;

/// Results kept for late presses.
const CLOSED_KEPT: usize = 256;
/// How often posting a result is tried, and the wait in between.
const RESULT_ATTEMPTS: u32 = 3;
const RETRY_WAIT: Duration = Duration::from_secs(2);

type Gate = Arc<tokio::sync::Mutex<()>>;

/// A vote that is still open.
struct ActiveVote {
    vote: Vote,
    /// `None` while the vote message is still being posted.
    message_id: Option<u64>,
    /// The text the message shows right now.
    shown: String,
    /// Held while the message is being updated, so updates arrive in order.
    gate: Gate,
}

/// Open votes, one per channel, and the results of the last closed ones.
#[derive(Default)]
pub(super) struct VoteTable {
    open: HashMap<u64, ActiveVote>,
    /// Result text by message ID, oldest first.
    closed: VecDeque<(u64, String)>,
}

impl VoteTable {
    /// Claims the channel for a new vote. Returns `false` if one is running.
    fn reserve(&mut self, channel_id: u64, vote: Vote) -> bool {
        if self.open.contains_key(&channel_id) {
            return false;
        }
        let active = ActiveVote {
            shown: vote.render_open(),
            vote,
            message_id: None,
            gate: Gate::default(),
        };
        self.open.insert(channel_id, active);
        true
    }

    fn find_mut(&mut self, message_id: u64) -> Option<&mut ActiveVote> {
        self.open
            .values_mut()
            .find(|active| active.message_id == Some(message_id))
    }

    /// The text the message should show, unless it already does.
    fn unshown(&mut self, message_id: u64) -> Option<String> {
        let active = self.find_mut(message_id)?;
        let text = active.vote.render_open();
        (text != active.shown).then_some(text)
    }

    /// Ends a vote and returns its result, which stays available for a while.
    fn close(&mut self, message_id: u64, rng: &mut impl RandomSource) -> Option<String> {
        let channel_id = *self
            .open
            .iter()
            .find(|(_, active)| active.message_id == Some(message_id))?
            .0;
        let vote = self.open.remove(&channel_id)?.vote;
        let text = vote.render_closed(vote.outcome(rng));
        if self.closed.len() == CLOSED_KEPT {
            self.closed.pop_front();
        }
        self.closed.push_back((message_id, text.clone()));
        Some(text)
    }

    /// Text for a message whose vote is over. `pressed` is the message as the
    /// presser saw it, which may be older than the result; it only counts for
    /// votes this process does not know, for example after a restart.
    fn ended_text(&self, message_id: u64, pressed: &str) -> String {
        let result = self.closed.iter().find(|(id, _)| *id == message_id);
        match result {
            Some((_, text)) => text.clone(),
            None if pressed.contains("投票結束") => pressed.to_owned(),
            None => format!("{pressed}\n（這個揪團已經失效了，要投票請重新開一個。）"),
        }
    }

    pub(super) fn message_deleted(&mut self, message_id: u64) {
        self.open
            .retain(|_, active| active.message_id != Some(message_id));
    }
}

impl BotState {
    pub(super) fn channel_has_vote(&self, channel_id: u64) -> bool {
        lock(&self.votes).open.contains_key(&channel_id)
    }

    /// See [`VoteTable::reserve`].
    pub(super) fn reserve_vote(&self, channel_id: u64, vote: Vote) -> bool {
        lock(&self.votes).reserve(channel_id, vote)
    }

    pub(super) fn release_vote(&self, channel_id: u64) {
        lock(&self.votes).open.remove(&channel_id);
    }
}

/// Posts the vote reserved for `channel_id` and closes it after `minutes`.
pub(super) async fn start(
    ctx: &serenity::Context,
    state: &BotState,
    channel_id: serenity::ChannelId,
    minutes: u64,
) -> Result<(), Error> {
    let rendered = lock(&state.votes)
        .open
        .get(&channel_id.get())
        .map(|active| (active.shown.clone(), buttons::vote_rows(&active.vote)));
    let Some((content, rows)) = rendered else {
        return Err("vote reservation disappeared before posting".into());
    };

    let builder = serenity::CreateMessage::new()
        .content(content)
        .components(rows)
        .allowed_mentions(serenity::CreateAllowedMentions::new());
    let message = match channel_id.send_message(&ctx.http, builder).await {
        Ok(message) => message,
        Err(error) => {
            state.release_vote(channel_id.get());
            return Err(error.into());
        }
    };
    let gate = {
        let mut votes = lock(&state.votes);
        let Some(active) = votes.open.get_mut(&channel_id.get()) else {
            return Err("vote reservation disappeared while posting".into());
        };
        active.message_id = Some(message.id.get());
        active.gate.clone()
    };

    let http = ctx.http.clone();
    let votes = state.votes.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(minutes * 60)).await;
        let _turn = gate.lock().await;
        let result = lock(&votes).close(message.id.get(), &mut SplitMix64::from_entropy());
        // Closed early, or the message was deleted.
        let Some(text) = result else {
            return;
        };
        let posted = retry(RETRY_WAIT, || {
            let edit = serenity::EditMessage::new()
                .content(&text)
                .components(vec![]);
            channel_id.edit_message(&http, message.id, edit)
        });
        if let Err(error) = posted.await {
            warn!(%error, "could not post the vote result");
        }
    });
    Ok(())
}

/// Tries a request again when it failed for a reason that may pass.
async fn retry<T, Attempt>(wait: Duration, mut request: impl FnMut() -> Attempt) -> Result<T, Error>
where
    Attempt: Future<Output = serenity::Result<T>>,
{
    let mut attempt = 1;
    loop {
        match request().await {
            Err(error) if attempt < RESULT_ATTEMPTS && may_pass(&error) => {
                attempt += 1;
                tokio::time::sleep(wait).await;
            }
            result => return Ok(result?),
        }
    }
}

/// `false` when Discord refused the request itself, for example because the
/// message is gone.
fn may_pass(error: &serenity::Error) -> bool {
    let serenity::Error::Http(error) = error else {
        return true;
    };
    !error
        .status_code()
        .is_some_and(|status| status.is_client_error())
}

/// Handles a press on a vote button.
pub(super) async fn press(
    ctx: &serenity::Context,
    state: &BotState,
    component: &serenity::ComponentInteraction,
    action: ButtonAction,
) -> Result<(), Error> {
    let message_id = component.message.id.get();
    let user_id = component.user.id;

    let open = lock(&state.votes)
        .find_mut(message_id)
        .map(|active| (active.gate.clone(), active.vote.initiator()));
    let Some((gate, initiator)) = open else {
        let text = lock(&state.votes).ended_text(message_id, &component.message.content);
        let response = buttons::update_response(text, Some(vec![]));
        component.create_response(&ctx.http, response).await?;
        return Ok(());
    };

    if action == ButtonAction::EndVote {
        let allowed = initiator == user_id.get()
            || is_moderator(
                ctx,
                component.guild_id,
                component.channel_id,
                user_id,
                component.member.as_ref(),
            )
            .await;
        if !allowed {
            let response = buttons::private_response("只有發起人或管理員可以提前結束。");
            component.create_response(&ctx.http, response).await?;
            return Ok(());
        }
    }

    // Discord drops a press that is not answered within 3 seconds, so answer
    // before waiting for others, and count the press only once that worked.
    component.defer(&ctx.http).await?;
    match action {
        ButtonAction::Vote(index) => {
            if let Some(active) = lock(&state.votes).find_mut(message_id) {
                active.vote.cast(user_id.get(), index);
            }
            let _turn = gate.lock().await;
            // The update of an earlier press may have included this one.
            let unshown = lock(&state.votes).unshown(message_id);
            let Some(text) = unshown else {
                return Ok(());
            };
            let edit = serenity::EditInteractionResponse::new().content(&text);
            component.edit_response(&ctx.http, edit).await?;
            if let Some(active) = lock(&state.votes).find_mut(message_id) {
                active.shown = text;
            }
        }
        ButtonAction::EndVote => {
            let _turn = gate.lock().await;
            let result = lock(&state.votes).close(message_id, &mut SplitMix64::from_entropy());
            let Some(text) = result else {
                return Ok(());
            };
            retry(RETRY_WAIT, || {
                let edit = serenity::EditInteractionResponse::new()
                    .content(&text)
                    .components(vec![]);
                component.edit_response(&ctx.http, edit)
            })
            .await?;
        }
        ButtonAction::Reroll { .. } => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meal::Meal;
    use crate::rng::tests::ScriptedRng;

    const CHANNEL: u64 = 1;
    const MESSAGE: u64 = 2;

    fn vote() -> Vote {
        Vote::new(
            vec!["火鍋".to_owned(), "拉麵".to_owned()],
            10,
            Meal::Dinner,
            3,
        )
    }

    /// A table with one posted vote.
    fn table() -> VoteTable {
        let mut table = VoteTable::default();
        assert!(table.reserve(CHANNEL, vote()));
        table.open.get_mut(&CHANNEL).unwrap().message_id = Some(MESSAGE);
        table
    }

    fn cast(table: &mut VoteTable, user_id: u64, index: usize) {
        table
            .find_mut(MESSAGE)
            .unwrap()
            .vote
            .cast(user_id, index)
            .unwrap();
    }

    #[test]
    fn one_vote_per_channel() {
        let mut table = table();
        assert!(!table.reserve(CHANNEL, vote()));
        assert!(table.reserve(CHANNEL + 1, vote()));
    }

    #[test]
    fn a_late_press_shows_the_result_instead_of_hiding_it() {
        let mut table = table();
        let pressed = table.find_mut(MESSAGE).unwrap().shown.clone();
        cast(&mut table, 10, 0);
        let result = table.close(MESSAGE, &mut ScriptedRng::zeros()).unwrap();
        assert!(result.contains("結果：火鍋"));

        assert!(table.find_mut(MESSAGE).is_none());
        assert_eq!(table.ended_text(MESSAGE, &pressed), result);
        // The timer finds nothing left to close.
        assert_eq!(table.close(MESSAGE, &mut ScriptedRng::zeros()), None);
        assert!(table.reserve(CHANNEL, vote()));
    }

    #[test]
    fn a_vote_lost_in_a_restart_says_so() {
        let table = VoteTable::default();
        let text = table.ended_text(MESSAGE, "揪團吃晚餐！");
        assert!(text.starts_with("揪團吃晚餐！\n"));
        assert!(text.contains("已經失效"));
        let result = "揪團吃晚餐，投票結束！";
        assert_eq!(table.ended_text(MESSAGE, result), result);
    }

    #[test]
    fn presses_that_are_already_shown_need_no_update() {
        let mut table = table();
        assert_eq!(table.unshown(MESSAGE), None);
        cast(&mut table, 10, 0);
        cast(&mut table, 11, 1);
        let text = table.unshown(MESSAGE).unwrap();
        assert!(text.contains("火鍋　1 票") && text.contains("拉麵　1 票"));
        table.find_mut(MESSAGE).unwrap().shown = text;
        assert_eq!(table.unshown(MESSAGE), None);
        assert_eq!(table.unshown(MESSAGE + 1), None);
    }

    #[test]
    fn only_the_last_results_are_kept() {
        let mut table = VoteTable::default();
        for id in 0..=CLOSED_KEPT as u64 {
            assert!(table.reserve(CHANNEL, vote()));
            table.open.get_mut(&CHANNEL).unwrap().message_id = Some(id);
            table.close(id, &mut ScriptedRng::zeros()).unwrap();
        }
        assert_eq!(table.closed.len(), CLOSED_KEPT);
        assert!(table.ended_text(0, "").contains("已經失效"));
        assert!(table.ended_text(1, "").contains("投票結束"));
    }

    #[test]
    fn deleting_the_message_ends_the_vote() {
        let mut table = table();
        table.message_deleted(MESSAGE + 1);
        assert!(table.find_mut(MESSAGE).is_some());
        table.message_deleted(MESSAGE);
        assert!(table.find_mut(MESSAGE).is_none());
    }

    /// Runs `retry` on requests that fail `failures` times. Returns whether it
    /// worked in the end and how many requests were made.
    async fn attempts(failures: u32) -> (bool, u32) {
        let mut made = 0;
        let result = retry(Duration::ZERO, || {
            made += 1;
            let failed = made <= failures;
            async move {
                if failed {
                    Err(serenity::Error::Other("connection lost"))
                } else {
                    Ok(())
                }
            }
        })
        .await;
        (result.is_ok(), made)
    }

    #[tokio::test]
    async fn posting_a_result_is_retried_a_few_times() {
        assert_eq!(attempts(0).await, (true, 1));
        assert_eq!(attempts(2).await, (true, 3));
        assert_eq!(attempts(9).await, (false, RESULT_ATTEMPTS));
    }
}
