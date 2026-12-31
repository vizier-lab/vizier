//! The candidate order among real models: the rule's choice, the usual model, then fallbacks.

use crate::collections::reader::Reading;
use crate::llm::failure::Cause;
use crate::schema::{RealModel, RouteInfo, RouteReason, Rule, RuleWhen};

/// A chat that has passed this many tokens fits a long-chat rule.
pub const LONG_CHAT_TOKENS: u64 = 200_000;

/// The candidates to try, and the models passed over with their reasons.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arrangement {
    pub candidates: Vec<RealModel>,
    pub skipped: Vec<(RealModel, Cause)>,
}

impl Arrangement {
    /// Whether every candidate was passed over for being paused.
    pub fn all_paused(&self) -> bool {
        !self.candidates.is_empty()
            && self.skipped.iter().all(|(_, cause)| *cause == Cause::Paused)
    }
}

/// Arrange the candidates: `first` (a rule's model) if any, then `steps` (the usual model and its
/// fallbacks). Duplicates keep the first. Not-able models are skipped with their cause. Paused
/// models are passed over unless every able model is paused.
pub fn arrange(
    first: Option<&RealModel>,
    steps: &[RealModel],
    able: impl Fn(&RealModel) -> Result<(), Cause>,
    paused: impl Fn(&RealModel) -> bool,
) -> Arrangement {
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut raw: Vec<RealModel> = Vec::new();
    for real in first.into_iter().chain(steps.iter()) {
        let key = (real.provider.to_string(), real.model.clone());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        raw.push(real.clone());
    }

    let mut able_unpaused = Vec::new();
    let mut able_paused = Vec::new();
    let mut skipped = Vec::new();
    for real in raw {
        match able(&real) {
            Err(cause) => skipped.push((real, cause)),
            Ok(()) => {
                if paused(&real) {
                    able_paused.push(real);
                } else {
                    able_unpaused.push(real);
                }
            }
        }
    }

    if able_unpaused.is_empty() && !able_paused.is_empty() {
        // Every able candidate is paused: try them in order anyway.
        for real in &able_paused {
            skipped.push((real.clone(), Cause::Paused));
        }
        return Arrangement {
            candidates: able_paused,
            skipped: Vec::new(),
        };
    }
    skipped.extend(able_paused.iter().map(|r| (r.clone(), Cause::Paused)));
    Arrangement {
        candidates: able_unpaused,
        skipped,
    }
}

/// What the rules need to know about one message.
pub struct RuleContext<'a> {
    pub rules: &'a [Rule],
    pub has_images: bool,
    pub has_references: bool,
    pub chat_tokens: u64,
    pub usual_window: Option<u64>,
    pub checkpoint_threshold: f64,
    pub last: Option<&'a RouteInfo>,
}

/// What the rule walk chose.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleChoice {
    Rule { real: RealModel, reason: RouteReason },
    FollowUp { real: RealModel, reason: Option<RouteReason> },
    None,
}

/// Whether a chat fits the long-chat condition: passed 200,000 tokens, or no longer fits the
/// usual model's window at the checkpoint threshold.
pub fn long_chat_fits(chat_tokens: u64, usual_window: Option<u64>, checkpoint_threshold: f64) -> bool {
    chat_tokens >= LONG_CHAT_TOKENS
        || usual_window.is_some_and(|window| {
            checkpoint_threshold > 0.0
                && chat_tokens as f64 > window as f64 * checkpoint_threshold
        })
}

enum Usability {
    Use,
    PassOver,
    Usual,
}

/// Walk the rules in order. The first that fits and whose model is able and not paused wins.
/// A topic rule asks the reader once, for every topic rule from the first one on; `F` keeps
/// `ctx.last.chosen` when it is still in this collection model and able.
pub async fn choose_rule<A, P, C, F, Fut>(
    ctx: RuleContext<'_>,
    able: A,
    paused: P,
    in_collection: C,
    ask_reader: F,
) -> RuleChoice
where
    A: Fn(&RealModel) -> Result<(), Cause>,
    P: Fn(&RealModel) -> bool,
    C: Fn(&RealModel) -> bool,
    F: FnOnce(Vec<String>) -> Fut,
    Fut: std::future::Future<Output = Option<Reading>>,
{
    let mut usability = |real: &RealModel| -> Usability {
        if able(real).is_err() {
            Usability::PassOver
        } else if paused(real) {
            Usability::Usual
        } else {
            Usability::Use
        }
    };
    let mut ask_reader = Some(ask_reader);
    let rules: &[Rule] = ctx.rules;
    let mut topic_list: Option<Vec<(usize, String)>> = None;
    let mut reader_answer: Option<Option<Reading>> = None;

    for (i, rule) in rules.iter().enumerate() {
        match rule.when {
            RuleWhen::References => {
                if !ctx.has_references {
                    continue;
                }
                match usability(&rule.r#use) {
                    Usability::PassOver => continue,
                    Usability::Usual => return RuleChoice::None,
                    Usability::Use => {
                        return RuleChoice::Rule {
                            real: rule.r#use.clone(),
                            reason: RouteReason::Rule {
                                when: RuleWhen::References,
                                topic: None,
                            },
                        };
                    }
                }
            }
            RuleWhen::Images => {
                if !ctx.has_images {
                    continue;
                }
                match usability(&rule.r#use) {
                    Usability::PassOver => continue,
                    Usability::Usual => return RuleChoice::None,
                    Usability::Use => {
                        return RuleChoice::Rule {
                            real: rule.r#use.clone(),
                            reason: RouteReason::Rule {
                                when: RuleWhen::Images,
                                topic: None,
                            },
                        };
                    }
                }
            }
            RuleWhen::LongChat => {
                if !long_chat_fits(ctx.chat_tokens, ctx.usual_window, ctx.checkpoint_threshold) {
                    continue;
                }
                match usability(&rule.r#use) {
                    Usability::PassOver => continue,
                    Usability::Usual => return RuleChoice::None,
                    Usability::Use => {
                        return RuleChoice::Rule {
                            real: rule.r#use.clone(),
                            reason: RouteReason::Rule {
                                when: RuleWhen::LongChat,
                                topic: None,
                            },
                        };
                    }
                }
            }
            RuleWhen::Topic => {
                if reader_answer.is_none() {
                    let topics: Vec<(usize, String)> = rules
                        .iter()
                        .enumerate()
                        .skip(i)
                        .filter_map(|(index, r)| match r.when {
                            RuleWhen::Topic => Some((
                                index,
                                r.topic.as_deref().unwrap_or("").trim().to_string(),
                            )),
                            _ => None,
                        })
                        .collect();
                    let answer = {
                        let ask = ask_reader.take().expect("the reader is asked once");
                        ask(topics.iter().map(|(_, t)| t.clone()).collect()).await
                    };
                    reader_answer = Some(answer);
                    topic_list = Some(topics);
                }
                let topics = topic_list.as_ref().expect("set when asked");
                let position = topics.iter().position(|(index, _)| *index == i);
                match reader_answer {
                    Some(None) => {
                        if let Some(last) = ctx.last
                            && in_collection(&last.chosen)
                            && able(&last.chosen).is_ok()
                        {
                            return RuleChoice::FollowUp {
                                real: last.chosen.clone(),
                                reason: match &last.reason {
                                    Some(RouteReason::Rule { .. }) => last.reason.clone(),
                                    _ => None,
                                },
                            };
                        }
                        continue;
                    }
                    Some(Some(Reading::FollowUp)) => {
                        let Some(last) = ctx.last else {
                            return RuleChoice::None;
                        };
                        if !in_collection(&last.chosen) || able(&last.chosen).is_err() {
                            return RuleChoice::None;
                        }
                        return RuleChoice::FollowUp {
                            real: last.chosen.clone(),
                            reason: match &last.reason {
                                Some(RouteReason::Rule { .. }) => last.reason.clone(),
                                _ => None,
                            },
                        };
                    }
                    Some(Some(Reading::Topic(number))) if position == Some(number - 1) => {
                        match usability(&rule.r#use) {
                            Usability::PassOver => continue,
                            Usability::Usual => return RuleChoice::None,
                            Usability::Use => {
                                return RuleChoice::Rule {
                                    real: rule.r#use.clone(),
                                    reason: RouteReason::Rule {
                                        when: RuleWhen::Topic,
                                        topic: rule.topic.clone(),
                                    },
                                };
                            }
                        }
                    }
                    _ => continue,
                }
            }
        }
    }
    RuleChoice::None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::provider::ProviderId;
    use crate::schema::CollectionModel;

    fn real(provider: &str, model: &str) -> RealModel {
        RealModel::new(ProviderId::new(provider).unwrap(), model)
    }

    fn able_all(_: &RealModel) -> Result<(), Cause> {
        Ok(())
    }

    #[test]
    fn duplicates_are_dropped_keeping_the_first() {
        let steps = vec![real("openai", "a"), real("anthropic", "b"), real("openai", "a")];
        let out = arrange(Some(&real("openai", "a")), &steps, able_all, |_| false);
        assert_eq!(out.candidates, vec![real("openai", "a"), real("anthropic", "b")]);
        assert!(out.skipped.is_empty());
    }

    #[test]
    fn a_rule_choice_comes_first_then_usual_then_fallbacks() {
        let steps = vec![real("openai", "usual"), real("anthropic", "fallback")];
        let out = arrange(Some(&real("google", "rule")), &steps, able_all, |_| false);
        assert_eq!(
            out.candidates,
            vec![real("google", "rule"), real("openai", "usual"), real("anthropic", "fallback")]
        );
    }

    #[test]
    fn not_able_models_are_passed_over_with_their_cause() {
        let steps = vec![real("openai", "small"), real("anthropic", "big")];
        let out = arrange(None, &steps, |r| {
            if r.model == "small" { Err(Cause::TooLong) } else { Ok(()) }
        }, |_| false);
        assert_eq!(out.candidates, vec![real("anthropic", "big")]);
        assert_eq!(out.skipped, vec![(real("openai", "small"), Cause::TooLong)]);
    }

    #[test]
    fn a_paused_model_is_passed_over_while_another_is_left() {
        let steps = vec![real("openai", "a"), real("anthropic", "b")];
        let out = arrange(None, &steps, able_all, |r| r.model == "a");
        assert_eq!(out.candidates, vec![real("anthropic", "b")]);
        assert_eq!(out.skipped, vec![(real("openai", "a"), Cause::Paused)]);
    }

    #[test]
    fn all_paused_tries_them_in_order_anyway() {
        let steps = vec![real("openai", "a"), real("anthropic", "b")];
        let out = arrange(None, &steps, able_all, |_| true);
        assert_eq!(out.candidates, steps);
        assert!(out.skipped.is_empty());
        assert!(out.all_paused());
    }

    #[test]
    fn nothing_able_is_empty() {
        let steps = vec![real("openai", "a")];
        let out = arrange(None, &steps, |_| Err(Cause::NoImages), |_| false);
        assert!(out.candidates.is_empty());
        assert_eq!(out.skipped, vec![(real("openai", "a"), Cause::NoImages)]);
    }

    fn rule(when: RuleWhen, topic: Option<&str>, model: RealModel) -> Rule {
        Rule {
            when,
            topic: topic.map(str::to_string),
            r#use: model,
        }
    }

    fn chain(rules: Vec<Rule>) -> crate::schema::CollectionModel {
        CollectionModel {
            id: "m-1".into(),
            name: "Everyday".into(),
            kind: crate::schema::CollectionKind::Chat,
            steps: vec![real("openai", "usual")],
            rules,
            reader: Some(real("openai", "reader")),
        }
    }

    fn context<'a>(
        model: &'a crate::schema::CollectionModel,
        has_images: bool,
    ) -> RuleContext<'a> {
        RuleContext {
            rules: &model.rules,
            has_images,
            has_references: false,
            chat_tokens: 10,
            usual_window: Some(1000),
            checkpoint_threshold: 0.8,
            last: None,
        }
    }

    #[tokio::test]
    async fn the_first_fitting_rule_wins() {
        let model = chain(vec![
            rule(RuleWhen::Images, None, real("google", "a")),
            rule(RuleWhen::Images, None, real("anthropic", "b")),
        ]);
        let choice = choose_rule(
            context(&model, true),
            |_| Ok(()),
            |_| false,
            |_| true,
            |_| std::future::ready(None),
        )
        .await;
        assert_eq!(
            choice,
            RuleChoice::Rule {
                real: real("google", "a"),
                reason: RouteReason::Rule { when: RuleWhen::Images, topic: None }
            }
        );
    }

    #[tokio::test]
    async fn a_rules_model_that_is_not_able_is_passed_over() {
        let model = chain(vec![
            rule(RuleWhen::Images, None, real("openai", "no-vision")),
            rule(RuleWhen::LongChat, None, real("anthropic", "big")),
        ]);
        let mut ctx = context(&model, true);
        ctx.chat_tokens = 900;
        ctx.usual_window = Some(1000);
        let choice = choose_rule(
            ctx,
            |r| if r.model == "no-vision" { Err(Cause::NoImages) } else { Ok(()) },
            |_| false,
            |_| true,
            |_| std::future::ready(None),
        )
        .await;
        assert_eq!(
            choice,
            RuleChoice::Rule {
                real: real("anthropic", "big"),
                reason: RouteReason::Rule { when: RuleWhen::LongChat, topic: None }
            }
        );
    }

    #[tokio::test]
    async fn a_rules_model_that_is_paused_gives_way_to_the_usual_one() {
        let model = chain(vec![rule(RuleWhen::Images, None, real("google", "a"))]);
        let choice = choose_rule(
            context(&model, true),
            |_| Ok(()),
            |r| r.model == "a",
            |_| true,
            |_| std::future::ready(None),
        )
        .await;
        assert_eq!(choice, RuleChoice::None);
    }

    #[tokio::test]
    async fn the_reader_is_asked_once_only_when_a_topic_rule_is_reached() {
        use std::cell::Cell;
        let model = chain(vec![
            rule(RuleWhen::Images, None, real("google", "images")),
            rule(RuleWhen::Topic, Some("code"), real("anthropic", "code")),
        ]);
        let calls = Cell::new(0);
        let choice = choose_rule(
            context(&model, true),
            |_| Ok(()),
            |_| false,
            |_| true,
            |_| {
                calls.set(calls.get() + 1);
                std::future::ready(Some(Reading::Topic(1)))
            },
        )
        .await;
        assert_eq!(calls.get(), 0, "an images rule above won before the reader was needed");
        assert!(matches!(
            choice,
            RuleChoice::Rule { real: chosen_real, .. } if chosen_real == real("google", "images")
        ));

        let model = chain(vec![
            rule(RuleWhen::Topic, Some("code"), real("anthropic", "code")),
            rule(RuleWhen::Topic, Some("legal"), real("google", "legal")),
        ]);
        let seen = std::cell::RefCell::new(vec![]);
        let choice = choose_rule(
            context(&model, false),
            |_| Ok(()),
            |_| false,
            |_| true,
            |topics| {
                *seen.borrow_mut() = topics;
                std::future::ready(Some(Reading::Topic(2)))
            },
        )
        .await;
        assert_eq!(calls.get(), 0, "the second walk has its own counter");
        assert_eq!(
            *seen.borrow(),
            vec!["code".to_string(), "legal".to_string()]
        );
        assert_eq!(
            choice,
            RuleChoice::Rule {
                real: real("google", "legal"),
                reason: RouteReason::Rule {
                    when: RuleWhen::Topic,
                    topic: Some("legal".into())
                }
            }
        );
    }

    #[tokio::test]
    async fn an_images_rule_between_topics_wins_before_the_matching_topic() {
        let model = chain(vec![
            rule(RuleWhen::Topic, Some("code"), real("anthropic", "code")),
            rule(RuleWhen::Images, None, real("google", "images")),
            rule(RuleWhen::Topic, Some("legal"), real("anthropic", "legal")),
        ]);
        let choice = choose_rule(
            context(&model, true),
            |_| Ok(()),
            |_| false,
            |_| true,
            |topics| {
                assert_eq!(topics.len(), 2);
                std::future::ready(Some(Reading::Topic(2)))
            },
        )
        .await;
        assert!(matches!(
            choice,
            RuleChoice::Rule { real: chosen_real, reason: RouteReason::Rule { when: RuleWhen::Images, .. } }
                if chosen_real == real("google", "images")
        ));
    }

    #[tokio::test]
    async fn a_follow_up_keeps_the_earlier_choice_when_it_is_able() {
        let model = chain(vec![
            rule(RuleWhen::Topic, Some("code"), real("anthropic", "code")),
        ]);
        let last = RouteInfo {
            collection: crate::config::provider::ProviderId::new("collection.12345678").unwrap(),
            model: "m-1".into(),
            chosen: real("anthropic", "code"),
            reason: Some(RouteReason::Rule {
                when: RuleWhen::Topic,
                topic: Some("code".into()),
            }),
        };
        let mut ctx = context(&model, false);
        ctx.last = Some(&last);
        let choice = choose_rule(
            ctx,
            |_| Ok(()),
            |_| false,
            |_| true,
            |_| std::future::ready(Some(Reading::FollowUp)),
        )
        .await;
        assert_eq!(
            choice,
            RuleChoice::FollowUp {
                real: real("anthropic", "code"),
                reason: Some(RouteReason::Rule {
                    when: RuleWhen::Topic,
                    topic: Some("code".into())
                })
            }
        );

        let mut ctx = context(&model, false);
        ctx.last = Some(&last);
        let choice = choose_rule(
            ctx,
            |_| Ok(()),
            |_| false,
            |_| false, // the earlier model is no longer in this collection model
            |_| std::future::ready(Some(Reading::FollowUp)),
        )
        .await;
        assert_eq!(choice, RuleChoice::None, "else the usual model");
    }

    #[tokio::test]
    async fn unsure_or_an_error_keeps_walking_to_later_rules() {
        let model = chain(vec![
            rule(RuleWhen::Topic, Some("code"), real("anthropic", "code")),
            rule(RuleWhen::Images, None, real("google", "images")),
        ]);
        let choice = choose_rule(
            context(&model, true),
            |_| Ok(()),
            |_| false,
            |_| true,
            |_| std::future::ready(None),
        )
        .await;
        assert!(matches!(
            choice,
            RuleChoice::Rule { real: chosen_real, .. } if chosen_real == real("google", "images")
        ));
    }
}
