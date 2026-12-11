// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

//! The decision layer (spec section 5): typed questions in, typed answers
//! with probabilities out, no text generation.
//!
//! Two implementations behind [`JevClient`]:
//!
//! - [`HttpJev`]: the hosted Jev API (`POST /v1/systemone`,
//!   through the Pilot relay by default), in its published schema
//!   (`https://api.typesafe.ai/openapi.json`, checked 2026-10-03 against
//!   the live API): [`wire_questions`] sends a choice's options as the keys
//!   of `criteria`, a score's legend as the `criteria` list and each
//!   question's text as `instructions`; [`parse_answers`] reads
//!   `{"answers": {name: answer}}` with a choice as
//!   `{"choice", "confidence", "probabilities": {option: p}}`, a noul as
//!   `{"noul": p}` and a score as `{"score", "confidence"}`.
//! - [`ScoreJev`]: the Lighthouse scorer (section 10.1): a small open model
//!   behind SGLang's `/v1/score`, one request per question, using the
//!   restricted softmax over label tokens for Choice, Noul and Score.
//!
//! Every answer is checked before use (principle 2): probabilities in
//! [0, 1], choice options from the question, every question answered.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::remote::{Remote, RemoteError};

/// One typed question.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Question {
    /// `criteria` is the question; `descriptions`, when not empty, say when
    /// each option applies (parallel to `options`). Jev's guidance:
    /// describe situations, not degrees.
    Choice {
        options: Vec<String>,
        criteria: String,
        descriptions: Vec<String>,
    },
    /// `criteria` is the literal yes/no question; `yes` and `no`, when not
    /// empty, describe what counts as each.
    Noul {
        criteria: String,
        yes: String,
        no: String,
    },
    Score {
        legend: Vec<String>,
        criteria: String,
    },
}

/// Jev Choice is capped at 255 options (section 5).
pub const MAX_CHOICE_OPTIONS: usize = 255;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DecideRequest {
    /// Redacted state: utterance and context.
    pub state: Value,
    pub questions: BTreeMap<String, Question>,
}

/// One typed answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Answer {
    /// Options with probabilities, most likely first.
    Choice {
        distribution: Vec<(String, f64)>,
        confidence: f64,
    },
    /// Probability of yes.
    Noul { p: f64 },
    /// Probability-weighted position on the legend (0 = first entry).
    Score { value: f64, confidence: f64 },
}

impl Answer {
    pub fn top(&self) -> Option<&str> {
        match self {
            Answer::Choice { distribution, .. } => distribution.first().map(|(o, _)| o.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Answers(pub BTreeMap<String, Answer>);

impl Answers {
    pub fn get(&self, name: &str) -> Option<&Answer> {
        self.0.get(name)
    }
}

#[async_trait]
pub trait JevClient: Send + Sync {
    async fn decide(&self, req: &DecideRequest, purpose: &str) -> Result<Answers, RemoteError>;
    /// Provider name for the egress log and settings.
    fn provider(&self) -> &str;
    /// Its questions never leave this machine.
    fn on_device(&self) -> bool {
        false
    }
}

fn bad(provider: &str, message: impl Into<String>) -> RemoteError {
    RemoteError::Decode {
        provider: provider.to_owned(),
        message: message.into(),
    }
}

fn prob(provider: &str, what: &str, v: Option<&Value>) -> Result<f64, RemoteError> {
    let p = v
        .and_then(Value::as_f64)
        .ok_or_else(|| bad(provider, format!("{what}: missing number")))?;
    if !(0.0..=1.0).contains(&p) {
        return Err(bad(provider, format!("{what}: {p} is not a probability")));
    }
    Ok(p)
}

/// The questions in Jev's request schema. A choice option has no
/// description (null): Jev reads it by its name.
pub fn wire_questions(questions: &BTreeMap<String, Question>) -> Value {
    let wire = |q: &Question| match q {
        Question::Choice {
            options,
            criteria,
            descriptions,
        } => json!({
            "type": "choice",
            "instructions": criteria,
            "criteria": options
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let d = descriptions.get(i).filter(|d| !d.is_empty());
                    (o.clone(), d.map_or(Value::Null, |d| Value::from(d.as_str())))
                })
                .collect::<serde_json::Map<_, _>>(),
        }),
        Question::Noul { criteria, yes, no } => {
            if yes.is_empty() && no.is_empty() {
                json!({"type": "noul", "instructions": criteria})
            } else {
                json!({"type": "noul", "instructions": criteria,
                       "criteria": {"true": yes, "false": no}})
            }
        }
        Question::Score { legend, criteria } => json!({
            "type": "score",
            "instructions": criteria,
            "criteria": legend,
        }),
    };
    Value::Object(
        questions
            .iter()
            .map(|(name, q)| (name.clone(), wire(q)))
            .collect(),
    )
}

/// Checks and converts a Jev reply against the questions asked.
pub fn parse_answers(
    provider: &str,
    req: &DecideRequest,
    body: &Value,
) -> Result<Answers, RemoteError> {
    let map = body
        .get("answers")
        .and_then(Value::as_object)
        .ok_or_else(|| bad(provider, "answers is not an object"))?;
    let mut out = BTreeMap::new();
    for (name, q) in &req.questions {
        let a = map
            .get(name)
            .ok_or_else(|| bad(provider, format!("no answer for {name}")))?;
        let answer = match q {
            Question::Choice { options, .. } => {
                let mut dist: Vec<(String, f64)> = match a.get("probabilities") {
                    Some(Value::Object(o)) => o
                        .iter()
                        .map(|(k, v)| Ok((k.clone(), prob(provider, name, Some(v))?)))
                        .collect::<Result<_, RemoteError>>()?,
                    _ => return Err(bad(provider, format!("{name}: no probabilities"))),
                };
                if let Some((unknown, _)) = dist.iter().find(|(o, _)| !options.contains(o)) {
                    return Err(bad(provider, format!("{name}: unknown option {unknown}")));
                }
                if dist.is_empty() {
                    return Err(bad(provider, format!("{name}: empty distribution")));
                }
                dist.sort_by(|a, b| b.1.total_cmp(&a.1));
                let confidence = match a.get("confidence") {
                    Some(v) => prob(provider, name, Some(v))?,
                    None => dist[0].1,
                };
                Answer::Choice {
                    distribution: dist,
                    confidence,
                }
            }
            Question::Noul { .. } => Answer::Noul {
                p: prob(provider, name, a.get("noul"))?,
            },
            Question::Score { legend, .. } => {
                let value = a
                    .get("score")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| bad(provider, format!("{name}: no value")))?;
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "a legend has a handful of entries"
                )]
                let max = legend.len().saturating_sub(1) as f64;
                if !(0.0..=max).contains(&value) {
                    return Err(bad(provider, format!("{name}: {value} outside the legend")));
                }
                let confidence = match a.get("confidence") {
                    Some(v) => prob(provider, name, Some(v))?,
                    None => 1.0,
                };
                Answer::Score { value, confidence }
            }
        };
        out.insert(name.clone(), answer);
    }
    Ok(Answers(out))
}

/// The hosted Jev API (through the Pilot relay by default).
pub struct HttpJev {
    pub remote: Remote,
    pub url: String,
    pub model: String,
    pub provider: String,
}

#[async_trait]
impl JevClient for HttpJev {
    async fn decide(&self, req: &DecideRequest, purpose: &str) -> Result<Answers, RemoteError> {
        for (name, q) in &req.questions {
            if let Question::Choice { options, .. } = q {
                if options.is_empty() || options.len() > MAX_CHOICE_OPTIONS {
                    return Err(bad(
                        &self.provider,
                        format!("{name}: {} options", options.len()),
                    ));
                }
            }
        }
        let body = json!({
            "model": self.model,
            "state": req.state,
            "questions": wire_questions(&req.questions),
        });
        let reply = self
            .remote
            .post_json(&self.provider, purpose, &self.url, &body)
            .await?;
        parse_answers(&self.provider, req, &reply.body)
    }

    fn provider(&self) -> &str {
        &self.provider
    }
}

/// Local mode's Jev: the phone's own parsers take what they can do without
/// a model (a timer, an alarm, music); everything else goes to the local
/// model. A choice among apps or actions (the two-stage tool routing) is
/// made by meaning, with a small embedding model on the phone, so the model
/// sees only the tools that can do it; by shared words while that model is
/// unavailable.
pub struct LocalJev {
    pub remote: Remote,
    /// OpenAI-compatible embeddings on this machine.
    pub embed_url: String,
    /// Options' embeddings: their descriptions rarely change.
    pub cache: std::sync::Mutex<std::collections::HashMap<String, Vec<f32>>>,
    /// The last request's embedding: each question of a turn ranks it.
    pub last_query: std::sync::Mutex<Option<(String, Vec<f32>)>>,
}

impl LocalJev {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "embeddings are compared as f32"
    )]
    async fn embed(&self, purpose: &str, texts: &[String]) -> Result<Vec<Vec<f32>>, RemoteError> {
        let body = json!({"model": "e5-small", "input": texts});
        let reply = self
            .remote
            .post_json("local", purpose, &self.embed_url, &body)
            .await?;
        let data = reply
            .body
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("local", "no embeddings"))?;
        let mut out = vec![Vec::new(); texts.len()];
        for (i, d) in data.iter().enumerate() {
            let at = d
                .get("index")
                .and_then(Value::as_u64)
                .map_or(i, |x| usize::try_from(x).unwrap_or(i));
            let v: Vec<f32> = d
                .get("embedding")
                .and_then(Value::as_array)
                .map_or_default(|a| {
                    a.iter()
                        .filter_map(Value::as_f64)
                        .map(|x| x as f32)
                        .collect()
                });
            if let Some(slot) = out.get_mut(at) {
                *slot = v;
            }
        }
        if out.iter().any(Vec::is_empty) {
            return Err(bad("local", "an embedding is missing"));
        }
        Ok(out)
    }

    /// [`rank`] by meaning: e5's query and passage forms, cosine similarity.
    async fn rank_by_meaning(
        &self,
        utterance: &str,
        options: &[String],
        descriptions: &[String],
    ) -> Result<Answer, RemoteError> {
        // An option described in lines is each line on its own, scored by
        // its best: an app's every action, not one blur of all of them.
        let lines: Vec<Vec<String>> = options
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let d = descriptions.get(i).map_or("", String::as_str);
                let name = o.replace(['.', '_'], " ");
                d.lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| format!("passage: {name} {l}").chars().take(1500).collect())
                    .collect::<Vec<String>>()
            })
            .map(|v: Vec<String>| if v.is_empty() { vec![String::new()] } else { v })
            .collect();
        let passages: Vec<String> = lines.iter().flatten().cloned().collect();
        let missing: Vec<String> = {
            let cache = self
                .cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut m: Vec<String> = passages
                .iter()
                .filter(|p| !p.is_empty() && !cache.contains_key(*p))
                .cloned()
                .collect();
            m.sort();
            m.dedup();
            m
        };
        // The query, then the new passages a few dozen at a time (the
        // first turn after a start has every app's actions to embed).
        let last = self
            .last_query
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .filter(|(u, _)| u == utterance);
        let query = if let Some((_, v)) = last {
            v
        } else {
            let v = self
                .embed("decide", &[format!("query: {utterance}")])
                .await?
                .into_iter()
                .next()
                .unwrap_or_default();
            *self
                .last_query
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some((utterance.to_owned(), v.clone()));
            v
        };
        let mut fresh = Vec::with_capacity(missing.len());
        for chunk in missing.chunks(32) {
            fresh.extend(
                chunk
                    .iter()
                    .cloned()
                    .zip(self.embed("decide", chunk).await?),
            );
        }
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.extend(fresh);
        let cosine = |a: &[f32], b: &[f32]| {
            let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
            let norm = |v: &[f32]| {
                v.iter()
                    .map(|x| x * x)
                    .sum::<f32>()
                    .sqrt()
                    .max(f32::EPSILON)
            };
            f64::from(dot / (norm(a) * norm(b)))
        };
        // e5's similarities sit close together: sharpened, and the words
        // the request shares with an option added (hybrid retrieval), at
        // most LEXICAL_MOST: a tie-breaker, as an app's many action lines
        // share stray words with anything ("How do rainbows form", forms).
        let words = lexical(utterance, options, descriptions);
        let scores: Vec<f64> = lines
            .iter()
            .zip(words)
            .map(|(ps, w)| {
                ps.iter()
                    .map(|p| cache.get(p).map_or(0.0, |v| cosine(&query, v)))
                    .fold(0.0, f64::max)
                    / SHARPEN
                    + w * LEXICAL_MOST
            })
            .collect();
        Ok(distribution(options, &scores))
    }
}

/// Words of `text`, lowercased, stemmed a little.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1)
        .map(|w| {
            let w = w.strip_suffix("ing").filter(|r| r.len() > 2).unwrap_or(w);
            let w = w.strip_suffix("es").filter(|r| r.len() > 2).unwrap_or(w);
            w.strip_suffix('s')
                .filter(|r| r.len() > 2)
                .unwrap_or(w)
                .to_owned()
        })
        .collect()
}

/// The options most like `utterance`, most likely first, by [`lexical`]
/// alone: its share read as a similarity, on the embeddings' scale, so a
/// clear match still reaches the phone's 0.6 for an app.
fn rank(utterance: &str, options: &[String], descriptions: &[String]) -> Answer {
    let scores: Vec<f64> = lexical(utterance, options, descriptions)
        .iter()
        .map(|w| w / SHARPEN)
        .collect();
    distribution(options, &scores)
}

/// The share of the request (0 to 1) each option's words cover; a word
/// counts the more, the fewer options have it.
fn lexical(utterance: &str, options: &[String], descriptions: &[String]) -> Vec<f64> {
    let asked = words(utterance);
    let texts: Vec<Vec<String>> = options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            words(&format!(
                "{o} {}",
                descriptions.get(i).map_or("", String::as_str)
            ))
        })
        .collect();
    #[allow(clippy::cast_precision_loss, reason = "a handful of options")]
    let n = texts.len().max(1) as f64;
    // How rare each asked word is among the options (one no option has
    // counts as rarest): one every option has weighs nothing, so "the",
    // "der" or "de" need no list in any language.
    let weight = |w: &String| {
        #[allow(clippy::cast_precision_loss, reason = "a handful of options")]
        let with = texts.iter().filter(|x| x.contains(w)).count().max(1) as f64;
        (n / with).ln()
    };
    let all: f64 = asked.iter().map(weight).sum();
    texts
        .iter()
        .map(|t| {
            if all <= 0.0 {
                return 0.0;
            }
            asked
                .iter()
                .filter(|w| t.contains(w))
                .map(weight)
                .sum::<f64>()
                / all
        })
        .collect()
}

/// e5's cosine similarities are divided by this.
const SHARPEN: f64 = 0.02;

/// The most the words a request shares with an option add to its meaning
/// score.
const LEXICAL_MOST: f64 = 2.0;

/// A runner-up intent this likely by meaning is a second thing asked: half
/// of what the pipeline's sure intent (0.6) leaves to all the others.
const ALSO_FROM: f64 = 0.2;

/// Options most likely first, from scores (softmax).
fn distribution(options: &[String], scores: &[f64]) -> Answer {
    let top = scores.iter().copied().fold(f64::MIN, f64::max);
    let total: f64 = scores.iter().map(|s| (s - top).exp()).sum();
    let mut distribution: Vec<(String, f64)> = options
        .iter()
        .cloned()
        .zip(scores.iter().map(|s| (s - top).exp() / total))
        .collect();
    distribution.sort_by(|a, b| b.1.total_cmp(&a.1));
    let confidence = distribution.first().map_or(0.0, |d| d.1);
    Answer::Choice {
        distribution,
        confidence,
    }
}

/// The yes-or-no questions the phone's router answers by meaning, from
/// their own examples, when each has examples of both answers close to
/// what is asked.
const BY_EXAMPLES: &[&str] = &[
    "several",
    "emergency",
    "recall",
    "dated",
    "followup",
    "refers",
];

/// Their yes counts from this likely: below it the request was as like a
/// no as a yes, or alike only in a word.
const BY_EXAMPLES_FROM: f64 = 0.8;

/// Requests the phone's router tells apart by meaning, as options of its
/// own beside the intents, each by examples in several languages: news
/// and recipes (searched first), a trip (guides searched first), whether a setting
/// is on and the time or date (answered by the phone). e5 could not
/// answer them as yes-or-no questions: "set a timer" was news at 0.9
/// (Pilot's evaluation).
const LOCAL_INTENTS: &[(&str, &[&str])] = &[
    (
        "news",
        &[
            "What's in the news today?",
            "Latest headlines.",
            "Was gibt es Neues?",
            "Cad é an nuacht?",
            "¿Qué noticias hay hoy?",
            "Who won the match last night?",
            "What's the share price of a company right now?",
            "Are prices going up this year?",
            "When does a shop or market open on Saturday?",
            "¿Qué ha pasado en el mundo esta semana?",
            "Was ist heute in der Welt passiert?",
            "How do I make brown bread?",
            "A recipe for a dish.",
            "Wie backe ich einen Apfelkuchen?",
            "¿Cómo se hace una tortilla de patatas?",
            "Conas a dhéanaim arán donn?",
        ],
    ),
    (
        "trip",
        &[
            "Plan a trip to a place.",
            "Things to do in a town this weekend.",
            "Where to stay on holiday.",
            "Was kann man in einer Stadt unternehmen?",
            "Cad atá le déanamh sa bhaile?",
            "¿Qué hacer en una ciudad el fin de semana?",
            "A day out with the kids.",
            "Plan a three-day trip.",
            "Ideas for a weekend away in the west.",
            "Cad atá le déanamh i gCorcaigh ag an deireadh seachtaine?",
        ],
    ),
    (
        "setting_status",
        &[
            "Is Wi-Fi on?",
            "Is Bluetooth switched on?",
            "Am I in airplane mode?",
            "Ist das WLAN an?",
            "An bhfuil Bluetooth ar siúl?",
            "¿Está activado el modo avión?",
            "Check whether mobile data is on.",
        ],
    ),
    (
        "clock",
        &[
            "What time is it?",
            "What's the time now?",
            "What day is it today?",
            "What's today's date?",
            "Wie spät ist es?",
            "Welcher Tag ist heute?",
            "¿Qué hora es?",
            "¿Qué día es hoy?",
            "Quelle heure est-il ?",
            "Cén t-am é?",
            "Do you know what the time is?",
            "Pourriez-vous me dire l'heure ?",
            "Können Sie mir sagen, wie spät es ist?",
        ],
    ),
];

/// More examples for some intents, in several languages, so the options
/// above do not take requests by having more lines than they do. A
/// contact is a placeholder by the time the router sees it.
const LOCAL_EXAMPLES: &[(&str, &[&str])] = &[
    (
        "timer",
        &[
            "Time ten minutes for me.",
            "Can you time twenty minutes?",
            "Count down five minutes.",
            "Stell einen Timer auf zehn Minuten.",
            "Pon un temporizador de diez minutos.",
            "Cuir amadóir ar siúl ar feadh deich nóiméad.",
        ],
    ),
    (
        "settings_page",
        &[
            "Where can I see how much storage is left?",
            "My phone is full, where do I free up space?",
            "Where do I check the battery health?",
            "Open the display settings.",
            "Where do I change the ringtone?",
            "Wo sehe ich, wie viel Speicher frei ist?",
            "¿Dónde veo el almacenamiento del teléfono?",
        ],
    ),
    (
        "device_toggle",
        &[
            "Turn off Wi-Fi.",
            "Put the phone in airplane mode.",
            "Schalte das WLAN aus.",
            "Apaga el wifi.",
            "Múch an wifi.",
            "Schalte den Flugmodus ein.",
            "Activa el modo avión.",
        ],
    ),
    (
        "open_ended",
        &[
            "What's the capital of France?",
            "Was ist die Hauptstadt von Frankreich?",
            "¿Cuál es la capital de Francia?",
            "Cad é príomhchathair na Fraince?",
            "Explain why the sky is blue.",
            "How long do I boil an egg?",
            "Who wrote this book?",
            "Give me an idea for dinner.",
            "Thanks, that's all.",
            "What are you able to help with?",
            "Wer hat dieses Buch geschrieben?",
            "¿Por qué el cielo es azul?",
            "How far away is the moon?",
            "Hi, how are you?",
            "Hallo, wie geht's?",
            "Hola, ¿qué tal?",
            "Dia duit.",
            "Why did you say that?",
        ],
    ),
    (
        "calculate",
        &[
            "How many grams is half a pound of flour?",
            "What's 12 times 14?",
            "What's 15% of 80?",
            "How many cups is 500 ml?",
            "Convert 5 miles to kilometres.",
            "Wie viel sind 20 Prozent von 150?",
            "¿Cuántos gramos son 8 onzas?",
            "Cé mhéad é 12 faoi 14?",
        ],
    ),
    (
        "note",
        &[
            "Make a note: the code is 4471.",
            "Note down that the boiler is due a service in May.",
            "Make a note: the spare key is under the mat.",
            "Jot down that the gate code changed.",
            "Mach eine Notiz: Milch kaufen.",
            "Notiere, dass das Auto im April zur Inspektion muss.",
            "Toma nota: comprar leche.",
            "Apunta que la llave está debajo del felpudo.",
            "Scríobh nóta: tá an eochair faoin mata.",
        ],
    ),
    (
        "message",
        &[
            "Text <CONTACT_1> that I'm on my way.",
            "Text <CONTACT_1> that I'm running late.",
            "Schreib <CONTACT_1>, dass ich später komme.",
            "Manda un mensaje a <CONTACT_1> diciendo que llego tarde.",
            "Seol téacs chuig <CONTACT_1>.",
        ],
    ),
    (
        "email",
        &[
            "Email <EMAIL_1> about the invoice.",
            "Draft an e-mail to <CONTACT_1> asking about Friday.",
            "Schreib eine E-Mail an <CONTACT_1>.",
            "Escribe un correo a <EMAIL_1>.",
            "Seol ríomhphost chuig <CONTACT_1>.",
        ],
    ),
    (
        "call",
        &[
            "Call <CONTACT_1>.",
            "Ruf <CONTACT_1> an.",
            "Llama a <CONTACT_1>.",
            "Cuir glao ar <CONTACT_1>.",
        ],
    ),
    (
        "weather",
        &[
            "What's the weather this weekend?",
            "Wie wird das Wetter morgen?",
            "¿Qué tiempo hará el fin de semana?",
            "Cén chaoi a mbeidh an aimsir amárach?",
            "Will it rain later?",
            "Should I bring an umbrella?",
            "Is it cold out?",
            "Brauche ich heute eine Jacke?",
            "¿Necesito abrigo esta tarde?",
        ],
    ),
];

/// The least share of the meaning a local option needs to count.
const LOCAL_INTENT_FROM: f64 = 0.5;

/// A handler's intent by meaning alone counts from this likely, when its
/// details parse from the words: then it is as sure as the words.
const DETERMINISTIC_BY_MEANING: f64 = 0.55;

#[async_trait]
impl JevClient for LocalJev {
    #[allow(
        clippy::too_many_lines,
        reason = "each question's answer, one after another"
    )]
    async fn decide(&self, req: &DecideRequest, purpose: &str) -> Result<Answers, RemoteError> {
        if purpose != "decide" {
            return Err(RemoteError::Offline);
        }
        let utterance = req
            .state
            .get("utterance")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut parsed = crate::intents::local_intent(utterance).map(|(intent, _)| intent);
        // What was asked, by meaning: every intent, not only the ones with
        // a handler ("Make a note to buy milk and eggs" is a note, not a
        // question).
        // With the phone's own options beside the intents (news, a trip,
        // whether a setting is on): one of those on top is the request,
        // when sure enough and not against a handler the words found ("what's
        // on today?" is the calendar); else an intent's share is among the
        // intents alone, as the phone's options took some of it ("call
        // Anna" went below the router's sure).
        let own = |o: &str| LOCAL_INTENTS.iter().any(|(n, _)| *n == o);
        let (meaning, next, local) = match req.questions.get("intent") {
            Some(Question::Choice {
                options,
                descriptions,
                ..
            }) => {
                let mut options = options.clone();
                let mut descriptions: Vec<String> = options
                    .iter()
                    .enumerate()
                    .map(|(i, o)| {
                        let more = LOCAL_EXAMPLES.iter().find(|(n, _)| n == o);
                        let d = descriptions.get(i).map_or("", String::as_str);
                        more.map_or_else(|| d.to_owned(), |(_, l)| format!("{d}\n{}", l.join("\n")))
                    })
                    .collect();
                for (name, lines) in LOCAL_INTENTS {
                    options.push((*name).to_owned());
                    descriptions.push(lines.join("\n"));
                }
                match self
                    .rank_by_meaning(utterance, &options, &descriptions)
                    .await
                {
                    Ok(Answer::Choice { distribution, .. })
                        if distribution.first().is_some_and(|(o, _)| own(o)) =>
                    {
                        let local = distribution
                            .first()
                            .filter(|(_, p)| parsed.is_none() && *p >= LOCAL_INTENT_FROM)
                            .map(|(o, _)| o.clone());
                        (None, None, local)
                    }
                    Ok(Answer::Choice { distribution, .. }) => {
                        let share: f64 = distribution
                            .iter()
                            .filter(|(o, _)| !own(o))
                            .map(|(_, p)| p)
                            .sum();
                        let mut intents = distribution
                            .into_iter()
                            .filter(|(o, _)| !own(o))
                            .map(|(o, p)| (o, p / share.max(f64::EPSILON)));
                        (intents.next(), intents.next(), None)
                    }
                    _ => (None, None, None),
                }
            }
            _ => (None, None, None),
        };
        // The words found a handler; the meaning may say another thing was
        // asked ("put the dentist in my calendar" is not a calendar query).
        if let (Some(intent), Some((top, _))) = (parsed, &meaning) {
            if top != intent && top != "open_ended" {
                log::debug!("words said {intent}, meaning {top}: to the model");
                parsed = None;
            }
        }
        let (intent, confidence, generation) = match (parsed, &meaning) {
            (Some(intent), _) => (intent.to_owned(), 1.0, 0.0),
            // Not one with a handler (the words decide those) nor the
            // camera: they act without the model.
            (None, Some((top, p)))
                if top != "open_ended"
                    && top != "camera_vision"
                    && !crate::intents::DETERMINISTIC.contains(&top.as_str()) =>
            {
                (top.clone(), *p, 0.0)
            }
            // A handler's request by meaning, with every detail it needs in
            // the words: "can you time half an hour for me" said no timer
            // word, and the model without its tools said it had no timer.
            (None, Some((top, p)))
                if *p >= DETERMINISTIC_BY_MEANING
                    && crate::intents::DETERMINISTIC.contains(&top.as_str())
                    && crate::intents::slots_for(top, utterance).is_ok() =>
            {
                (top.clone(), 1.0, 0.0)
            }
            // Reading the calendar changes nothing, so the meaning alone may
            // ask for it: "am I free tomorrow" names no calendar, and the
            // model without its tools said it had no access to one.
            (None, Some((top, p))) if top == "calendar_query" && *p >= 0.4 => {
                (top.clone(), *p, 0.0)
            }
            _ => ("open_ended".to_owned(), 0.5, 1.0),
        };
        log::debug!("intent {intent} at {confidence:.2}, next {next:?}");
        // Something else asked as well ("turn off Bluetooth and open the
        // display settings"): not one sure action for the pipeline.
        let also =
            next.filter(|(_, p)| parsed.is_none() && intent != "open_ended" && *p >= ALSO_FROM);
        let mut out = BTreeMap::new();
        for (name, q) in &req.questions {
            let answer = match (name.as_str(), q) {
                ("intent", _) => Answer::Choice {
                    distribution: std::iter::once((intent.clone(), confidence))
                        .chain(also.clone())
                        .collect(),
                    confidence,
                },
                ("needs_generation", _) => Answer::Noul { p: generation },
                ("needs_web", _) => Answer::Noul {
                    p: if local.as_deref() == Some("news") {
                        0.9
                    } else {
                        0.0
                    },
                },
                ("place_plan", _) => Answer::Noul {
                    p: if local.as_deref() == Some("trip") {
                        0.9
                    } else {
                        0.0
                    },
                },
                ("clock", _) => Answer::Noul {
                    p: if local.as_deref() == Some("clock") {
                        0.9
                    } else {
                        0.0
                    },
                },
                // Which setting, only when the request asks whether one is on.
                (
                    "status",
                    Question::Choice {
                        options,
                        descriptions,
                        ..
                    },
                ) => {
                    let asked = local.as_deref() == Some("setting_status");
                    let ranked = if asked {
                        let (o, d): (Vec<String>, Vec<String>) = options
                            .iter()
                            .cloned()
                            .zip(descriptions.iter().cloned())
                            .filter(|(o, _)| o != "none")
                            .unzip();
                        self.rank_by_meaning(utterance, &o, &d).await.ok()
                    } else {
                        None
                    };
                    ranked.unwrap_or_else(|| Answer::Choice {
                        distribution: vec![("none".into(), 1.0)],
                        confidence: 1.0,
                    })
                }
                (
                    _,
                    Question::Choice {
                        options,
                        descriptions,
                        ..
                    },
                ) => match self.rank_by_meaning(utterance, options, descriptions).await {
                    Ok(a) => a,
                    Err(e) => {
                        log::warn!("local embeddings: {e}; ranking by words");
                        rank(utterance, options, descriptions)
                    }
                },
                // These by meaning, the request against their yes and no
                // examples, each on its own: as options beside the intents
                // they took the intents' share ("will I need a coat today?"
                // was weather at 0.30 and the date at 0.29).
                (name, Question::Noul { yes, no, .. }) if BY_EXAMPLES.contains(&name) => {
                    let options = ["yes".to_owned(), "no".to_owned()];
                    match self
                        .rank_by_meaning(utterance, &options, &[yes.clone(), no.clone()])
                        .await
                    {
                        Ok(Answer::Choice { distribution, .. }) => {
                            let p = distribution
                                .iter()
                                .find(|(o, _)| o == "yes")
                                .map_or(0.0, |(_, p)| *p);
                            Answer::Noul {
                                p: if p >= BY_EXAMPLES_FROM { p } else { 0.0 },
                            }
                        }
                        _ => Answer::Noul { p: 0.0 },
                    }
                }
                // The rest e5 cannot answer as yes or no (thinking first, a
                // reply that says it is done): no.
                (_, Question::Noul { .. }) => Answer::Noul { p: 0.0 },
                (_, Question::Score { .. }) => Answer::Score {
                    value: 0.0,
                    confidence: 1.0,
                },
            };
            out.insert(name.clone(), answer);
        }
        Ok(Answers(out))
    }

    fn provider(&self) -> &'static str {
        "local"
    }

    fn on_device(&self) -> bool {
        loopback(&self.embed_url)
    }
}

/// Whether `url` is served on this machine.
fn loopback(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.host_str().is_some_and(|h| {
            h == "localhost"
                || h.trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|a| a.is_loopback())
        })
    })
}

/// A label the scorer model can answer with, and its token id in that
/// model's tokenizer (configuration, since it depends on the model).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct LabelToken {
    pub text: String,
    pub token_id: u32,
}

/// Listed options (label, text) and the label tokens to score.
type Labelled = (Vec<(String, String)>, Vec<u32>);

/// The Lighthouse scorer: SGLang `/v1/score` over an open model.
///
/// Each question becomes one prompt that lists the options with labels
/// ("A. alarm", "B. timer", ...) and ends in "Answer:". SGLang returns the
/// softmax restricted to the label tokens, which is the distribution.
/// Noul uses the yes and no tokens; Score labels the legend and reports
/// the probability-weighted position.
pub struct ScoreJev {
    pub remote: Remote,
    pub url: String,
    pub model: String,
    pub provider: String,
    pub labels: Vec<LabelToken>,
    pub yes: LabelToken,
    pub no: LabelToken,
}

impl ScoreJev {
    fn prompt(state: &Value, criteria: &str, listed: &[(String, String)]) -> String {
        let mut p =
            format!("You answer with a single label.\nState: {state}\nQuestion: {criteria}\n");
        if !listed.is_empty() {
            p.push_str("Options:\n");
            for (label, text) in listed {
                writeln!(p, "{label}. {text}").ok();
            }
        }
        p
    }

    async fn score(
        &self,
        purpose: &str,
        query: String,
        tokens: Vec<u32>,
    ) -> Result<Vec<f64>, RemoteError> {
        let body = json!({
            "model": self.model,
            "query": query,
            "items": ["Answer:"],
            "label_token_ids": tokens,
            "apply_softmax": true,
            "item_first": false,
        });
        let reply = self
            .remote
            .post_json(&self.provider, purpose, &self.url, &body)
            .await?;
        let row = reply
            .body
            .get("scores")
            .and_then(|s| s.get(0))
            .and_then(Value::as_array)
            .ok_or_else(|| bad(&self.provider, "no scores[0]"))?;
        let probs: Vec<f64> = row
            .iter()
            .map(|v| prob(&self.provider, "score", Some(v)))
            .collect::<Result<_, _>>()?;
        if probs.len() != tokens.len() {
            return Err(bad(&self.provider, "score count differs from labels"));
        }
        Ok(probs)
    }

    fn labelled(&self, items: &[String]) -> Result<Labelled, RemoteError> {
        if items.len() > self.labels.len() {
            return Err(bad(
                &self.provider,
                format!(
                    "{} options but only {} labels configured",
                    items.len(),
                    self.labels.len()
                ),
            ));
        }
        let listed = self
            .labels
            .iter()
            .zip(items)
            .map(|(l, t)| (l.text.clone(), t.clone()))
            .collect();
        let tokens = self
            .labels
            .iter()
            .take(items.len())
            .map(|l| l.token_id)
            .collect();
        Ok((listed, tokens))
    }
}

#[async_trait]
impl JevClient for ScoreJev {
    async fn decide(&self, req: &DecideRequest, purpose: &str) -> Result<Answers, RemoteError> {
        let mut calls = Vec::new();
        for (name, q) in &req.questions {
            let (query, tokens, kind) = match q {
                Question::Choice {
                    options, criteria, ..
                } => {
                    let (listed, tokens) = self.labelled(options)?;
                    (Self::prompt(&req.state, criteria, &listed), tokens, q)
                }
                Question::Noul { criteria, .. } => {
                    let listed = vec![
                        (self.yes.text.clone(), "yes".to_owned()),
                        (self.no.text.clone(), "no".to_owned()),
                    ];
                    (
                        Self::prompt(&req.state, criteria, &listed),
                        vec![self.yes.token_id, self.no.token_id],
                        q,
                    )
                }
                Question::Score { legend, criteria } => {
                    let (listed, tokens) = self.labelled(legend)?;
                    (Self::prompt(&req.state, criteria, &listed), tokens, q)
                }
            };
            calls.push(async move {
                let probs = self.score(purpose, query, tokens).await?;
                Ok::<_, RemoteError>((name.clone(), kind, probs))
            });
        }
        let results = futures_util::future::try_join_all(calls).await?;
        let mut out = BTreeMap::new();
        for (name, q, probs) in results {
            let answer = match q {
                Question::Choice { options, .. } => {
                    let mut dist: Vec<(String, f64)> =
                        options.iter().cloned().zip(probs.iter().copied()).collect();
                    dist.sort_by(|a, b| b.1.total_cmp(&a.1));
                    let confidence = dist.first().map_or(0.0, |d| d.1);
                    Answer::Choice {
                        distribution: dist,
                        confidence,
                    }
                }
                Question::Noul { .. } => Answer::Noul { p: probs[0] },
                Question::Score { .. } => {
                    #[allow(clippy::cast_precision_loss, reason = "legend positions are small")]
                    let value = probs.iter().enumerate().map(|(i, p)| i as f64 * p).sum();
                    let confidence = probs.iter().copied().fold(0.0, f64::max);
                    Answer::Score { value, confidence }
                }
            };
            out.insert(name, answer);
        }
        Ok(Answers(out))
    }

    fn provider(&self) -> &str {
        &self.provider
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
mod tests {

    #[test]
    fn one_stray_shared_word_is_a_tie_breaker() {
        let options = ["general".to_owned(), "pacific".to_owned()];
        let descriptions = [
            "A question answered from knowledge.\nAn explanation: why or how something happens."
                .to_owned(),
            "Send a form on a page.\nFill in a field on a page.".to_owned(),
        ];
        let w = lexical("How do rainbows form", &options, &descriptions);
        assert!(w[1] <= 0.5, "{w:?}");
        assert!(w.iter().all(|x| *x <= 1.0), "{w:?}");
    }

    #[test]
    fn embeddings_on_this_machine_only() {
        assert!(loopback("http://127.0.0.1:8091/v1/embeddings"));
        assert!(loopback("http://[::1]:8091/v1/embeddings"));
        assert!(loopback("http://localhost:8091/v1/embeddings"));
        assert!(!loopback("https://embed.example.com/v1/embeddings"));
        assert!(!loopback("not a url"));
    }

    #[test]
    fn ranking_by_words_alone_can_be_sure() {
        let mut options: Vec<String> = (0..24).map(|i| format!("org.example.app{i}")).collect();
        let mut descriptions: Vec<String> = (0..24).map(|i| format!("Open page {i}.")).collect();
        options.push("org.example.notes".into());
        descriptions.push("Make a note.\nSearch notes for text.".into());
        let Answer::Choice {
            distribution,
            confidence,
        } = rank("search my notes for the cabin", &options, &descriptions)
        else {
            panic!("a choice")
        };
        assert_eq!(distribution[0].0, "org.example.notes");
        assert!(confidence >= 0.6, "{confidence}");
    }

    use super::*;

    #[test]
    fn words_most_options_have_weigh_little_in_any_language() {
        let options = ["alarm", "music", "note", "weather"].map(str::to_owned);
        let descriptions = [
            "alarma de la mañana",
            "música de la radio",
            "nota de la compra",
            "tiempo",
        ]
        .map(str::to_owned);
        let w = lexical("tiempo de la semana", &options, &descriptions);
        assert!(w[3] > w[0] * 2.0, "{w:?}");
    }

    fn req() -> DecideRequest {
        let mut q = BTreeMap::new();
        q.insert(
            "intent".into(),
            Question::Choice {
                options: vec!["timer".into(), "alarm".into(), "open_ended".into()],
                criteria: "c".into(),
                descriptions: Vec::new(),
            },
        );
        q.insert(
            "needs_generation".into(),
            Question::Noul {
                criteria: "c".into(),
                yes: String::new(),
                no: String::new(),
            },
        );
        q.insert(
            "ambiguity".into(),
            Question::Score {
                legend: vec!["clear".into(), "minor gaps".into(), "missing".into()],
                criteria: "c".into(),
            },
        );
        DecideRequest {
            state: json!({"utterance": "x"}),
            questions: q,
        }
    }

    #[test]
    fn request_uses_jevs_schema() {
        let v = wire_questions(&req().questions);
        assert_eq!(v["intent"]["type"], "choice");
        assert_eq!(v["intent"]["instructions"], "c");
        assert!(v["intent"]["criteria"]["alarm"].is_null());
        assert_eq!(v["intent"]["criteria"].as_object().unwrap().len(), 3);
        assert_eq!(v["needs_generation"]["type"], "noul");
        assert_eq!(v["needs_generation"]["instructions"], "c");
        assert_eq!(v["ambiguity"]["type"], "score");
        assert_eq!(v["ambiguity"]["criteria"][2], "missing");
    }

    #[test]
    fn parses_a_live_reply() {
        // jev-1.13.0's reply to section 5.1's questions, 2026-10-03, with
        // the intent options cut to the three asked here.
        let body = json!({"model": "jev-1.13.0", "answers": {
            "intent": {"type": "choice", "choice": "timer", "confidence": 1.0,
                       "probabilities": {"timer": 1.0, "alarm": 0.0, "open_ended": 0.0}},
            "needs_generation": {"type": "noul", "noul": 0.63},
            "ambiguity": {"type": "score", "score": 1.13, "confidence": 0.11,
                          "legend": {"0": "clear", "1": "minor gaps", "2": "missing"},
                          "probabilities": {"0": 0.23, "1": 0.41, "2": 0.36}}
        }, "usage": {"input_tokens": 490, "output_tokens": 150}});
        let a = parse_answers("jev", &req(), &body).unwrap();
        assert_eq!(a.get("intent").unwrap().top(), Some("timer"));
        assert_eq!(a.get("needs_generation"), Some(&Answer::Noul { p: 0.63 }));
        match a.get("ambiguity").unwrap() {
            Answer::Score { value, confidence } => {
                assert!((value - 1.13).abs() < 1e-9);
                assert!((confidence - 0.11).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rejects_untyped_answers() {
        let ok =
            json!({"answers": {"needs_generation": {"noul": 0.1}, "ambiguity": {"score": 0.0}}});
        let mut bad_option = ok.clone();
        bad_option["answers"]["intent"] = json!({"probabilities": {"launch_missiles": 1.0}});
        assert!(parse_answers("jev", &req(), &bad_option).is_err());
        let mut bad_prob = ok.clone();
        bad_prob["answers"]["intent"] = json!({"probabilities": {"timer": 1.5}});
        assert!(parse_answers("jev", &req(), &bad_prob).is_err());
        let mut bad_score = ok.clone();
        bad_score["answers"]["intent"] = json!({"probabilities": {"timer": 1.0}});
        bad_score["answers"]["ambiguity"] = json!({"score": 7.0});
        assert!(parse_answers("jev", &req(), &bad_score).is_err());
        assert!(parse_answers("jev", &req(), &ok).is_err(), "missing intent");
        let bare = json!({"intent": {"probabilities": {"timer": 1.0}}});
        assert!(
            parse_answers("jev", &req(), &bare).is_err(),
            "no answers object"
        );
    }
}
