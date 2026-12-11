// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

//! The whole pipeline against fake Jev and LLM servers: routing by the
//! section 5.2 thresholds, redaction on the wire, placeholder restore,
//! region fail-closed, tool validation with one retry, confirmation cards,
//! the privacy switch, the Lighthouse scorer and the egress log.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{chat_text, chat_tool, daemon, jev_reply, phone_model_daemon, FakeHttp, Log, Reply};
use pilotd::pipeline::Card;
use serde_json::{json, Value};

fn route_server(
    jev: Value,
    llm: impl Fn(usize) -> Reply + Send + Sync + 'static,
) -> impl Fn(&common::Seen, usize) -> Reply + Send + Sync + 'static {
    move |req, i| match req.path.as_str() {
        "/v1/jev" => Reply::ok(jev.clone()),
        "/v1/llm/chat/completions" => llm(i),
        _ => Reply {
            status: 404,
            headers: vec![],
            body: json!({}),
            delay: Duration::ZERO,
        },
    }
}

fn text_of(card: &Card) -> String {
    match card {
        Card::Response { text, .. }
        | Card::Clarify { text, .. }
        | Card::Offline { text, .. }
        | Card::Camera { text, .. }
        | Card::Error { text, .. }
        | Card::Timer { text, .. }
        | Card::Alarm { text, .. }
        | Card::Reminder { text, .. }
        | Card::Agenda { text, .. }
        | Card::Answer { text, .. }
        | Card::Memory { text, .. } => text.clone(),
        Card::Confirm { detail, .. } => detail.clone(),
    }
}

#[tokio::test]
async fn confident_intent_runs_the_handler_without_an_llm() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("reminder", 0.93), ("alarm", 0.05)], 0.05, 0.1),
        |_| panic!("no LLM call on the deterministic path"),
    ))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("Remind me to ring Anna at 7pm", false).await;
    assert_eq!(r.route, "handler");
    assert_eq!(
        text_of(&r.cards[0]),
        "I'll remind you to ring Anna at 19:00."
    );
    // Original text, on the device, for the reminder itself.
    let midnight = 1_790_966_550 - (18 * 3600 + 42 * 60 + 30);
    assert_eq!(
        log.all(),
        [format!("reminder ring Anna @{}", midnight + 19 * 3600)]
    );
    // Redacted text on the wire, in the section 5.1 shape.
    let sent = &srv.seen("/v1/jev")[0].body;
    assert_eq!(sent["model"], "jev-latest");
    assert_eq!(
        sent["state"]["utterance"],
        "Remind me to ring <CONTACT_1> at 7pm"
    );
    assert!(sent["state"]["local_time"]
        .as_str()
        .unwrap()
        .starts_with("18:42, "));
    assert!(sent["state"].get("context").is_none(), "no unknown fields");
    // Jev's guidance: options described, literal yes/no questions.
    assert!(sent["questions"]["intent"]["criteria"]["timer"].is_string());
    assert!(sent["questions"]["needs_web"]["criteria"]["true"].is_string());
    assert_eq!(sent["questions"]["intent"]["type"], "choice");
    assert_eq!(
        sent["questions"]["intent"]["criteria"]
            .as_object()
            .unwrap()
            .len(),
        18
    );
    assert!(sent["questions"]["ambiguity"]["criteria"][2]
        .as_str()
        .unwrap()
        .starts_with("A detail the request cannot do without"));
    // Egress: one Jev call, logged without payload; decision recorded.
    let eg = d.store.egress(0).unwrap();
    assert_eq!(eg.len(), 1);
    assert_eq!(
        (
            eg[0].provider.as_str(),
            eg[0].purpose.as_str(),
            eg[0].result.as_str()
        ),
        ("jev", "decide", "ok")
    );
    assert!(eg[0].bytes_out > 0);
    let dec = d.store.decisions(0).unwrap();
    assert_eq!(
        (dec[0].route.as_str(), dec[0].outcome.as_str()),
        ("handler", "done")
    );
}

#[tokio::test]
async fn ambiguity_asks_one_templated_question_then_completes_locally() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("timer", 0.9)], 0.05, 1.6),
        |_| panic!("no LLM call when clarifying"),
    ))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("set a timer", false).await;
    assert_eq!(r.route, "clarify");
    assert_eq!(
        r.cards[0],
        Card::Clarify {
            text: "How long should the timer be?".into(),
            intent: "timer".into()
        }
    );
    let r = d.pipeline.ask("ten minutes", false).await;
    assert_eq!(r.route, "clarified");
    assert_eq!(text_of(&r.cards[0]), "Timer set for 10 minutes.");
    assert_eq!(
        srv.seen("/v1/jev").len(),
        1,
        "the answer needs no second Jev call"
    );
    assert_eq!(log.all(), ["timer 600 None"]);
}

#[tokio::test]
async fn an_answer_that_does_not_complete_the_request_continues_it() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("timer", 0.9)], 0.05, 1.6),
        |_| panic!("no LLM call when clarifying"),
    ))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    assert_eq!(d.pipeline.ask("set a timer", false).await.route, "clarify");
    // Not a length on its own: the whole request goes on, not "a long one"
    // as a new conversation.
    let r = d.pipeline.ask("a long one", false).await;
    assert_eq!(r.route, "clarify");
    assert_eq!(
        srv.seen("/v1/jev")[1].body["state"]["utterance"],
        "set a timer a long one"
    );
    let empty = log.all();
    assert!(empty.is_empty(), "{empty:?}");
}

#[tokio::test]
async fn handler_intent_with_missing_slot_clarifies() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("alarm", 0.95)], 0.0, 0.2),
        |_| panic!(),
    ))
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    let r = d.pipeline.ask("wake me up", false).await;
    assert_eq!(
        text_of(&r.cards[0]),
        "What time should I set the alarm for?"
    );
}

#[tokio::test]
async fn a_timer_is_corrected_and_cancelled() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("timer", 0.95)], 0.0, 0.2),
        |_| panic!(),
    ))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    d.pipeline.ask("Set a timer for 5 minutes", false).await;
    let r = d.pipeline.ask("Make it 10 minutes instead", false).await;
    assert_eq!(text_of(&r.cards[0]), "Timer set for 10 minutes.");
    // The 5-minute timer (the first one set) gave way to the new one.
    let all = log.all();
    assert_eq!(all[0], "timer 300 None");
    assert_eq!(all[1], "timer 600 None");
    assert_eq!(all[2], "cancel 11", "{all:?}");
    let r = d.pipeline.ask("Cancel the timer", false).await;
    assert_eq!(text_of(&r.cards[0]), "Timer cancelled.");
    assert_eq!(log.all()[3], "cancel 12");
    // Nothing of that kind left to cancel: said so, nothing cancelled.
    let r = d.pipeline.ask("cancel my alarm", false).await;
    assert!(
        text_of(&r.cards[0]).starts_with("I haven't set an alarm"),
        "{:?}",
        r.cards
    );
    assert_eq!(log.all().len(), 4);
}

#[tokio::test]
async fn a_follow_up_is_asked_in_the_conversation_so_far() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.8)], 0.9, 0.2),
        |i| {
            Reply::us(chat_text(match i {
                0 => "Sami Pienimäki runs Jolla.",
                _ => "He was born in 1978.",
            }))
        },
    ))
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    d.pipeline
        .ask("Who is the CEO of Jolla? Mail anna@example.org", false)
        .await;
    let r = d.pipeline.ask("How old is he?", false).await;
    assert_eq!(text_of(&r.cards[0]), "He was born in 1978.");
    let calls = srv.seen("/v1/llm/chat/completions");
    let msgs = calls[1].body["messages"].as_array().unwrap();
    let said: Vec<(&str, &str)> = msgs
        .iter()
        .map(|m| {
            (
                m["role"].as_str().unwrap(),
                m["content"].as_str().unwrap_or(""),
            )
        })
        .collect();
    // System, the first exchange (redacted as any question is), the follow-up.
    assert_eq!(said.len(), 4, "{said:?}");
    assert_eq!(said[1].0, "user");
    assert!(
        said[1].1.starts_with("Who is the CEO of Jolla?"),
        "{said:?}"
    );
    assert!(!said[1].1.contains("example.org"), "{said:?}");
    assert_eq!(said[2], ("assistant", "Sami Pienimäki runs Jolla."));
    assert_eq!(said[3].0, "user");
    assert!(said[3].1.ends_with("]\n\nHow old is he?"), "{said:?}");

    // A new conversation forgets it.
    d.pipeline.clear_history();
    d.pipeline.ask("How old is he?", false).await;
    let calls = srv.seen("/v1/llm/chat/completions");
    assert_eq!(calls[2].body["messages"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn open_ended_goes_to_qwen_redacted_and_restored() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.8), ("message", 0.1)], 0.9, 0.2),
        |_| {
            Reply::us(chat_text(
                "You could write to <CONTACT_1> at <EMAIL_1> and say thanks.",
            ))
        },
    ))
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    let r = d
        .pipeline
        .ask("How should I thank Anna Virtanen, anna@example.org?", false)
        .await;
    assert_eq!(r.route, "qwen");
    assert_eq!(
        text_of(&r.cards[0]),
        "You could write to Anna Virtanen at anna@example.org and say thanks."
    );
    let sent = &srv.seen("/v1/llm/chat/completions")[0].body;
    let wire = sent.to_string();
    assert!(
        !wire.contains("Anna") && !wire.contains("example.org"),
        "{wire}"
    );
    assert_eq!(sent["model"], "qwen/qwen3.8-27b");
    assert_eq!(
        sent["reasoning_effort"], "low",
        "a model in the cloud thinks before choosing a tool"
    );
    assert!(sent["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["function"]["name"] == "timer_set"));
    assert!(
        !sent["tools"].to_string().contains("messages_send"),
        "unavailable tools are not offered"
    );
    let eg = d.store.egress(0).unwrap();
    assert_eq!(eg[0].provider, "groq");
    assert_eq!(eg[0].result, "ok");
}

#[tokio::test]
async fn hinted_route_passes_top_two_and_uses_low_effort() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("calendar_add", 0.6), ("reminder", 0.3)], 0.4, 0.3),
        |_| Reply::us(chat_text("Sure.")),
    ))
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    let r = d.pipeline.ask("dentist thursday", false).await;
    assert_eq!(r.route, "qwen_hints");
    let sent = &srv.seen("/v1/llm/chat/completions")[0].body;
    let turn = sent["messages"].as_array().unwrap().last().unwrap()["content"]
        .as_str()
        .unwrap();
    assert!(
        turn.contains("calendar_add (0.60), reminder (0.30)"),
        "{turn}"
    );
    assert_eq!(sent["reasoning_effort"], "low");
}

#[tokio::test]
async fn reply_outside_the_allowed_regions_is_dropped() {
    // The default allowed regions are eu and us: both answer.
    for region in ["us", "EU"] {
        let srv = FakeHttp::start(route_server(
            jev_reply(&[("open_ended", 0.9)], 0.9, 0.0),
            move |_| Reply::stamped(chat_text("Once upon a time."), region),
        ))
        .await;
        let d = daemon(&srv.base, &Arc::new(Log::default()), None);
        let r = d.pipeline.ask("tell me a story", false).await;
        assert_eq!(text_of(&r.cards[0]), "Once upon a time.", "{region}");
    }

    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.9)], 0.9, 0.0),
        |_| Reply::stamped(chat_text("secret answer"), "ap-south"),
    ))
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    let r = d.pipeline.ask("tell me a story", false).await;
    let t = text_of(&r.cards[0]);
    assert!(t.contains("couldn't confirm where it was processed"), "{t}");
    assert!(!t.contains("secret"));
    let eg = d.store.egress(0).unwrap();
    assert_eq!(eg[0].result, "region-blocked");

    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.9)], 0.9, 0.0),
        |_| Reply::ok(chat_text("no header at all")),
    ))
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    let r = d.pipeline.ask("tell me a story", false).await;
    assert!(matches!(r.cards[0], Card::Error { .. }));
}

#[tokio::test]
async fn invalid_tool_call_is_returned_once_then_the_turn_fails() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("timer", 0.6), ("alarm", 0.3)], 0.2, 0.2),
        |_| Reply::us(chat_tool("timer_set", r#"{"seconds": "ten"}"#)),
    ))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("timer please, about ten", false).await;
    assert_eq!(
        text_of(&r.cards[0]),
        "Pilot couldn't do that. Try asking another way."
    );
    let calls = srv.seen("/v1/llm/chat/completions");
    assert_eq!(calls.len(), 2, "rejected once, back to the model once");
    let msgs = calls[1].body["messages"].as_array().unwrap();
    let tool_msg = msgs.iter().find(|m| m["role"] == "tool").unwrap();
    assert!(tool_msg["content"]
        .as_str()
        .unwrap()
        .contains("/seconds: expected integer"));
    assert!(log.all().is_empty(), "nothing executed");
    assert_eq!(d.store.decisions(0).unwrap()[0].outcome, "failed");
}

#[tokio::test]
async fn corrected_tool_call_runs_and_the_model_summarises() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("timer", 0.6), ("alarm", 0.3)], 0.2, 0.2),
        |i| match i {
            0 => Reply::us(chat_tool("timer_set", r#"{"seconds": "ten"}"#)),
            1 => Reply::us(chat_tool(
                "timer_set",
                r#"{"seconds": 600, "label": "tea"}"#,
            )),
            _ => Reply::us(chat_text("Your tea timer is running.")),
        },
    ))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("tea timer, ten minutes-ish", false).await;
    // The timer's own card first, then the model's words.
    assert!(matches!(&r.cards[0], Card::Timer { seconds: 600, label: Some(l), .. } if l == "tea"));
    assert_eq!(text_of(&r.cards[1]), "Your tea timer is running.");
    assert_eq!(log.all(), ["timer 600 Some(\"tea\")"]);
    let third = &srv.seen("/v1/llm/chat/completions")[2].body;
    assert_eq!(third["reasoning_effort"], "low");
    let last = third["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert!(last["content"]
        .as_str()
        .unwrap()
        .contains("Timer set for 10 minutes"));
}

#[tokio::test]
async fn outbound_call_waits_for_a_confirmation_card() {
    // After the yes the model has its next round, and answers.
    let srv = FakeHttp::start(route_server(jev_reply(&[("call", 0.95)], 0.1, 0.1), |i| {
        Reply::us(if i == 1 {
            chat_text("Calling.")
        } else {
            chat_tool("call_dial", r#"{"number": "<PHONE_1>"}"#)
        })
    }))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("call +358 40 123 4567", false).await;
    let Card::Confirm {
        id,
        title,
        detail,
        tool,
        outbound,
        ..
    } = &r.cards[0]
    else {
        panic!("{r:?}")
    };
    assert_eq!(
        (title.as_str(), detail.as_str(), tool.as_str()),
        ("Call", "Call +358 40 123 4567", "call.dial")
    );
    assert!(*outbound);
    assert!(log.all().is_empty(), "nothing dialled before the yes");
    assert!(!srv.seen("/v1/llm/chat/completions")[0]
        .body
        .to_string()
        .contains("358"));

    let done = d.pipeline.confirm(id, true).await;
    assert_eq!(text_of(&done.cards[0]), "Calling +358 40 123 4567.");
    assert_eq!(log.all(), ["dial +358 40 123 4567"]);
    assert_eq!(d.store.decisions(0).unwrap()[0].outcome, "confirmed");
    // A card is good for one answer.
    let again = d.pipeline.confirm(id, true).await;
    assert!(matches!(again.cards[0], Card::Error { .. }));

    let r = d.pipeline.ask("call +358 40 123 4567", false).await;
    let Card::Confirm { id, .. } = &r.cards[0] else {
        panic!()
    };
    let no = d.pipeline.confirm(id, false).await;
    assert_eq!(text_of(&no.cards[0]), "Cancelled.");
    assert_eq!(log.all().len(), 1);
}

#[tokio::test]
async fn flight_mode_needs_a_card_wifi_does_not() {
    // Two things at once, as the router says.
    let mut jev = jev_reply(&[("device_toggle", 0.9)], 0.1, 0.1);
    jev["answers"]["several"] = json!({"noul": 0.9});
    let srv = FakeHttp::start(route_server(jev, |i| match i {
        0 => Reply::us(chat_tool(
            "device_toggle",
            r#"{"target": "wifi", "state": "off"}"#,
        )),
        1 => Reply::us(chat_tool(
            "device_toggle",
            r#"{"target": "flight_mode", "state": "on"}"#,
        )),
        _ => Reply::us(chat_text("ok")),
    }))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("wifi off then flight mode", false).await;
    assert_eq!(log.all(), ["toggle Wifi false"]);
    assert!(matches!(&r.cards[0], Card::Confirm { tool, .. } if tool == "device.toggle"));
}

#[tokio::test]
async fn privacy_switch_offline_keeps_local_intents_and_sends_nothing() {
    let srv =
        FakeHttp::start(|_: &common::Seen, _| panic!("no network while the switch is engaged"))
            .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    d.apply_privacy(true, None).await;
    assert!(d.offline.is_offline());
    assert_eq!(log.all(), ["speech stopped", "voice stopped"]);
    let r = d.pipeline.ask("set a timer for 5 minutes", false).await;
    assert_eq!(r.route, "offline");
    assert_eq!(text_of(&r.cards[0]), "Timer set for 5 minutes.");
    let r = d.pipeline.ask("pause", false).await;
    assert_eq!(text_of(&r.cards[0]), "Paused.");
    let r = d.pipeline.ask("why is the sky blue", false).await;
    assert!(matches!(r.cards[0], Card::Offline { .. }));
    let empty = d.store.egress(0).unwrap();
    assert!(empty.is_empty(), "{empty:?}");
    assert!(srv.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn engaging_the_switch_abandons_a_request_in_flight() {
    let srv = FakeHttp::start(|_: &common::Seen, _| {
        let mut r = Reply::ok(jev_reply(&[("open_ended", 0.9)], 0.9, 0.0));
        r.delay = Duration::from_secs(3);
        r
    })
    .await;
    let log = Arc::new(Log::default());
    let d = Arc::new(daemon(&srv.base, &log, None));
    let d2 = Arc::clone(&d);
    let turn = tokio::spawn(async move {
        d2.pipeline
            .ask("what's the capital of Finland", false)
            .await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    d.apply_privacy(true, None).await;
    let r = tokio::time::timeout(Duration::from_secs(1), turn)
        .await
        .expect("dropped at once, not after the reply")
        .unwrap();
    assert!(matches!(r.cards[0], Card::Offline { .. }), "{r:?}");
    assert_eq!(d.store.egress(0).unwrap()[0].result, "offline");
}

#[tokio::test]
async fn privacy_drops_pending_confirmations() {
    let srv = FakeHttp::start(route_server(jev_reply(&[("call", 0.95)], 0.1, 0.1), |_| {
        Reply::us(chat_tool("call_dial", r#"{"number": "112"}"#))
    }))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("call 112", false).await;
    let Card::Confirm { id, .. } = &r.cards[0] else {
        panic!()
    };
    d.apply_privacy(true, None).await;
    assert_eq!(d.pipeline.pending_count(), 0);
    let r = d.pipeline.confirm(id, true).await;
    assert!(matches!(r.cards[0], Card::Error { .. }));
    assert!(!log.all().iter().any(|l| l.starts_with("dial")));
}

#[tokio::test]
async fn jev_down_still_sets_a_timer() {
    let srv = FakeHttp::start(|_: &common::Seen, _| Reply {
        status: 503,
        headers: vec![],
        body: json!({}),
        delay: Duration::ZERO,
    })
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    let r = d.pipeline.ask("timer for 90 seconds", false).await;
    assert_eq!(r.route, "local");
    assert_eq!(text_of(&r.cards[0]), "Timer set for 1 minute 30 seconds.");
    assert_eq!(d.store.egress(0).unwrap()[0].result, "http-503");
    let r = d.pipeline.ask("tell me a joke", false).await;
    assert!(text_of(&r.cards[0]).contains("couldn't get an answer from its model"));
}

#[tokio::test]
async fn consent_withdrawn_means_local_only() {
    let srv = FakeHttp::start(|_: &common::Seen, _| panic!("no network without consent")).await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    d.live.lock().unwrap().consent.text_qa = false;
    let r = d.pipeline.ask("what's on my calendar today", false).await;
    assert_eq!(r.route, "no-consent");
    let t = text_of(&r.cards[0]);
    assert!(
        t.starts_with("1 event today: ") && t.ends_with(" Standup."),
        "{t}"
    );
    let r = d.pipeline.ask("write me a poem", false).await;
    assert!(text_of(&r.cards[0]).starts_with("Cloud answers are off"));
}

/// Both models on the phone (Marathon's local mode).
fn local_daemon(base: &str, timeout_secs: u64) -> pilotd::daemon::Daemon {
    local_daemon_logged(base, timeout_secs, &Arc::new(Log::default()))
}

fn local_daemon_logged(base: &str, timeout_secs: u64, log: &Arc<Log>) -> pilotd::daemon::Daemon {
    let config = pilotd::config::Config::parse(&format!(
        r#"
        timeout_secs = {timeout_secs}
        web_search_url = "{base}/v1/search"
        [privacy]
        source = "none"
        [backends.standard.jev]
        kind = "local"
        url = "{base}/v1/embeddings"
        [backends.standard.llm]
        url = "{base}/v1/llm/chat/completions"
        provider = "local"
        allowed_regions = ["device"]
        "#
    ))
    .unwrap();
    pilotd::daemon::build(pilotd::daemon::Options {
        config,
        data_dir: None,
        session: None,
        system: None,
        adapters: Some(common::fake_adapters(log)),
        credential: Some(pilotd::remote::Credential::None),
        now: || pilotd::localtime::LocalNow::fixed_utc(1_790_966_550),
    })
    .unwrap()
}

/// The phone's model without tools answers "ACTION" for something to
/// do, sometimes after an answer: one to this question stands when the
/// tools then do nothing, the last answer again does not.
#[tokio::test]
async fn an_answer_before_action_stands_unless_it_is_an_earlier_one() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.8), ("note", 0.1)], 0.9, 0.1),
        |i| {
            Reply::stamped(
                chat_text(match i {
                    0 => "The capital of Japan is Tokyo.",
                    1 => "The capital of Japan is Tokyo.\nACTION",
                    2 => "What should the note say?",
                    3 => "About 384,400 km.\nACTION",
                    _ => "Sorry, I have no tool for that.",
                }),
                "device",
            )
        },
    ))
    .await;
    let d = phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    d.pipeline.ask("What is the capital of Japan?", false).await;
    let r = d.pipeline.ask("Make a note", false).await;
    assert_eq!(
        text_of(r.cards.last().unwrap()),
        "What should the note say?"
    );
    let r = d.pipeline.ask("How far is the moon?", false).await;
    assert_eq!(text_of(r.cards.last().unwrap()), "About 384,400 km.");
}

/// Weather by a guess ("Is the beach in Salthill busy today?" was
/// weather at 0.26 by meaning) does not keep a question off the web.
#[tokio::test]
async fn an_unsure_weather_guess_still_searches_first() {
    let srv = FakeHttp::start(route_server(
        json!({"answers": {
            "intent": {"probabilities": {"weather": 0.26, "open_ended": 0.2}, "confidence": 0.26},
            "needs_generation": {"noul": 0.9},
            "needs_web": {"noul": 0.9}, "several": {"noul": 0.0}, "reasoning": {"noul": 0.0}, "place_plan": {"noul": 0.0}, "dated": {"noul": 0.0}, "clock": {"noul": 0.0}, "emergency": {"noul": 0.0}, "recall": {"noul": 0.0}, "followup": {"noul": 0.0}, "refers": {"noul": 0.0}, "status": {"probabilities": {"none": 1.0}},
            "ambiguity": {"score": 0.5, "confidence": 0.9}
        }}),
        |_| Reply::stamped(chat_text("Busy enough."), "device"),
    ))
    .await;
    let d = phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    d.pipeline
        .ask("Is the beach in Salthill busy today?", false)
        .await;
    assert_eq!(srv.seen("/v1/search").len(), 1);
}

/// "Keep Pilot on this phone" (typed questions' consent off) keeps the web
/// out of a turn, not the model on the phone: it still answers.
#[tokio::test]
async fn consent_off_keeps_the_model_on_the_phone() {
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/search" => panic!("no web search without consent"),
        "/v1/embeddings" => Reply::ok(json!({"data": []})),
        _ => Reply::stamped(chat_text("A footrace of 42.195 km."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    d.live.lock().unwrap().consent.text_qa = false;
    let r = d
        .pipeline
        .ask("what is the latest news about the marathon", false)
        .await;
    assert_ne!(r.route, "no-consent");
    assert_eq!(text_of(&r.cards[0]), "A footrace of 42.195 km.");
    let chats = srv.seen("/v1/llm/chat/completions");
    assert!(!chats.is_empty());
    assert!(
        !chats[0].body.to_string().contains("web_search"),
        "the web tool is not offered"
    );
    assert!(srv.seen("/v1/search").is_empty());
}

/// Wiring only (the evaluation measures e5 itself): a request the phone's
/// router places on its news option is searched first; one on "open
/// ended" is not.
#[tokio::test]
async fn the_phones_news_option_searches_first() {
    const NEWS: [&str; 3] = [
        "Was gibt es heute Neues in Berlin?",
        "Cad é an nuacht is déanaí?",
        "¿Qué ha pasado hoy en Dublín?",
    ];
    let srv = FakeHttp::start(move |req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |t| {
            if t.starts_with("passage: news ") || NEWS.iter().any(|n| t == format!("query: {n}")) {
                vec![1]
            } else if t.starts_with("passage: open ended ") || t == "query: Why do we have seasons?"
            {
                vec![2]
            } else {
                vec![0]
            }
        }),
        "/v1/search" => Reply::ok(json!({"items": []})),
        _ => Reply::stamped(chat_text("An answer."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    for (i, q) in NEWS.iter().enumerate() {
        d.pipeline.ask(q, false).await;
        assert_eq!(srv.seen("/v1/search").len(), i + 1, "{q}");
    }
    d.pipeline.ask("Why do we have seasons?", false).await;
    assert_eq!(srv.seen("/v1/search").len(), NEWS.len());
}

/// Wiring only: a request the router reads as about the clock, in any
/// language, reaches the phone's model with the time and the date, in the
/// language it is written in; a greeting with neither.
#[tokio::test]
async fn the_phone_model_is_told_the_time_when_asked_it() {
    const ASKED: &str = "Wie viel Uhr haben wir?";
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |t| {
            if t == "passage: yes Wie spät ist es?" || t == format!("query: {ASKED}") {
                vec![1]
            } else {
                vec![0]
            }
        }),
        _ => Reply::stamped(chat_text("An answer."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    let system = || {
        srv.seen("/v1/llm/chat/completions").last().unwrap().body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let now = pilotd::localtime::LocalNow::fixed_utc(1_790_966_550);
    let german = pilotd::lang::Locale::parse("de").unwrap();
    d.pipeline.ask(ASKED, false).await;
    let told = system();
    assert!(
        told.contains(&format!(
            "It is {} on {}",
            now.hhmm(),
            now.long_date_in(&german)
        )),
        "{told}"
    );
    assert!(told.ends_with(" Reply in German."), "{told}");
    d.pipeline.ask("hey", false).await;
    let told = system();
    assert!(!told.contains("It is "), "{told}");
}

/// The phone's router asks e5 only the yes-or-no questions it has close
/// examples of both answers for; not thinking first, nor whether a reply
/// says it is done: it could not tell, and it answers no.
#[tokio::test]
async fn the_phones_router_asks_e5_few_yes_or_no_questions() {
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |_| vec![0]),
        _ => Reply::stamped(chat_text("Done, it is set."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    d.pipeline
        .ask("Schalte das WLAN aus und danach den Flugmodus ein", false)
        .await;
    for e in srv.seen("/v1/embeddings") {
        let input = e.body["input"].to_string();
        assert!(
            !input.contains("Think it through") && !input.contains("All set."),
            "{input}"
        );
    }
}

/// Wiring only: the router's "reasoning" yes makes the model think at
/// more length.
#[tokio::test]
async fn reasoning_asked_for_thinks_at_more_length() {
    let mut jev = jev_reply(&[("open_ended", 0.9)], 0.9, 0.1);
    jev["answers"]["reasoning"] = json!({"noul": 0.9});
    let srv = FakeHttp::start(route_server(jev, |_| {
        Reply::us(chat_text("17 times 23 is 391."))
    }))
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    d.pipeline
        .ask("piénsalo paso a paso: ¿cuánto es 17 por 23?", false)
        .await;
    let chats = srv.seen("/v1/llm/chat/completions");
    assert_eq!(chats[0].body["reasoning_effort"], "medium");
}

/// Wiring only: a reply the router says claims an action, with no tool
/// behind it, goes back to the model once.
#[tokio::test]
async fn a_reply_the_router_says_is_done_goes_back_once() {
    let srv = FakeHttp::start(|req: &common::Seen, i| match req.path.as_str() {
        "/v1/jev" if req.body["questions"].get("says_done").is_some() => {
            Reply::ok(json!({"answers": {"says_done": {"noul": 0.9}}}))
        }
        "/v1/jev" => Reply::ok(jev_reply(&[("navigation", 0.9)], 0.1, 0.1)),
        _ => Reply::us(chat_text(if i == 0 {
            "Listo, la ruta a casa ya está abierta."
        } else {
            "No puedo abrir la ruta."
        })),
    })
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    d.pipeline.ask("llévame a casa", false).await;
    let chats = srv.seen("/v1/llm/chat/completions");
    assert_eq!(chats.len(), 2, "sent back once");
    let last = chats[1].body["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["content"]
        .to_string();
    assert!(last.contains("no tool ran"), "{last}");
}

/// Wiring only: a request on the phone router's trip option is searched
/// first for guides, as asked; one on "open ended" is not.
#[tokio::test]
async fn the_phones_trip_option_searches_guides_first() {
    const TRIPS: [&str; 3] = [
        "Was kann man am Wochenende in Galway unternehmen?",
        "Cad atá le déanamh i gCorcaigh?",
        "¿Qué ver en Dingle con niños?",
    ];
    const NOT: &str = "¿Cuál es la capital de Finlandia?";
    let srv = FakeHttp::start(move |req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |t| {
            if t.starts_with("passage: trip ") || TRIPS.iter().any(|q| t == format!("query: {q}")) {
                vec![1]
            } else if t.starts_with("passage: open ended ") || t == format!("query: {NOT}") {
                vec![2]
            } else {
                vec![0]
            }
        }),
        "/v1/search" => Reply::ok(json!({"items": []})),
        _ => Reply::stamped(chat_text("An answer."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    for (i, q) in TRIPS.iter().enumerate() {
        d.pipeline.ask(q, false).await;
        let searched = srv.seen("/v1/search");
        assert_eq!(searched.len(), i + 1, "{q}");
        assert_eq!(searched[i].body["fresh"], false, "{q}");
        assert_eq!(searched[i].body["query"], *q, "searched as asked");
    }
    d.pipeline.ask(NOT, false).await;
    assert_eq!(srv.seen("/v1/search").len(), TRIPS.len());
}

/// Wiring only: a request on the phone router's setting-status option is
/// answered by the phone, for the setting it ranks first; one on "turn a
/// setting on or off" is not.
#[tokio::test]
async fn the_phones_setting_status_option_is_answered_on_the_phone() {
    const ASKED: [(&str, usize, &str); 3] = [
        ("Ist das WLAN an?", 1, "wi-fi"),
        ("An bhfuil Bluetooth ar siúl?", 2, "bluetooth"),
        ("¿Está activado el modo avión?", 3, "flight mode"),
    ];
    const CHANGE: &str = "Schalte das WLAN aus";
    let srv = FakeHttp::start(move |req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |t| {
            let option = |o: &str| t.starts_with(&format!("passage: {o} "));
            if let Some((_, d, _)) = ASKED.iter().find(|(q, ..)| t == format!("query: {q}")) {
                vec![5, *d]
            } else if option("setting status") {
                vec![5]
            } else if option("wifi") {
                vec![1]
            } else if option("bluetooth") {
                vec![2]
            } else if option("flight mode") {
                vec![3]
            } else if option("device toggle") || t == format!("query: {CHANGE}") {
                vec![6]
            } else {
                vec![0]
            }
        }),
        _ => Reply::stamped(chat_text("An answer."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    for (q, _, setting) in ASKED {
        let r = d.pipeline.ask(q, false).await;
        assert_eq!(r.route, "local", "{q}");
        assert!(
            text_of(&r.cards[0]).to_lowercase().starts_with(setting),
            "{q}: {:?}",
            r.cards
        );
    }
    let r = d.pipeline.ask(CHANGE, false).await;
    assert_ne!(r.route, "local");
}

/// Wiring only: a request on the phone router's clock option that needs
/// the time is answered from the clock, without the model; one about the
/// weather is not.
#[tokio::test]
async fn the_phones_clock_option_is_answered_from_the_clock() {
    const ASKED: [&str; 3] = ["What time is it?", "Wie spät ist es?", "¿Qué hora es?"];
    const WEATHER: &str = "Will it rain later?";
    let srv = FakeHttp::start(move |req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |t| {
            let asked = ASKED.iter().any(|q| t == format!("query: {q}"));
            if asked || t.starts_with("passage: clock ") || t == "passage: yes What time is it?" {
                vec![5]
            } else if t == format!("query: {WEATHER}") || t.starts_with("passage: weather ") {
                vec![6]
            } else {
                vec![0]
            }
        }),
        _ => Reply::stamped(chat_text("It is sunny in Dublin."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    for q in ASKED {
        let r = d.pipeline.ask(q, false).await;
        assert_eq!(r.route, "local", "{q}");
        let text = text_of(&r.cards[0]);
        assert!(text.as_bytes().get(2) == Some(&b':'), "{q}: {text}");
    }
    assert!(srv.seen("/v1/llm/chat/completions").is_empty());
    let r = d.pipeline.ask(WEATHER, false).await;
    assert_ne!(r.route, "local");
}

/// Wiring only: a request on the phone router's "message" intent goes to
/// the phone's model on the short prompt with the contact lookup and the
/// draft, not to an English parser.
#[tokio::test]
async fn a_text_in_any_language_takes_the_short_prompt() {
    const TEXTS: [&str; 3] = [
        "Text Anna I quit",
        "Schreib Anna, dass ich kündige",
        "Cuir téacs chuig Anna go bhfuil mé déanach",
    ];
    let message = "passage: message Send someone a text or chat message.";
    let srv = FakeHttp::start(move |req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |t| {
            if t == message || (t.starts_with("query: ") && t.contains("<CONTACT_1>")) {
                vec![1]
            } else {
                vec![0]
            }
        }),
        _ => Reply::stamped(chat_text("no"), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    for q in TEXTS {
        let before = srv.seen("/v1/llm/chat/completions").len();
        d.pipeline.ask(q, false).await;
        let chats = srv.seen("/v1/llm/chat/completions");
        assert!(chats.len() > before, "{q}: the model drafts it");
        let first = &chats[before].body;
        let tools = first["tools"].to_string();
        assert!(
            tools.contains("contacts_lookup") && tools.contains("messages_draft"),
            "{q}: {tools}"
        );
    }
}

/// The phone's model reads the whole prompt before its first word: it is
/// sent the last four exchanges, not ten.
#[tokio::test]
async fn the_phone_model_gets_a_short_conversation() {
    // Each request refers back, as "Tell me more about it." does.
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => common::embeddings(req, |t| {
            if t.contains("fact") || t.contains("Tell me more about it") {
                vec![1]
            } else {
                vec![2]
            }
        }),
        _ => Reply::stamped(chat_text("An answer."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    for i in 0..7 {
        d.pipeline.ask(&format!("tell me fact {i}"), false).await;
    }
    let chats = srv.seen("/v1/llm/chat/completions");
    let messages = chats.last().unwrap().body["messages"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(
        messages,
        1 + 4 * 2 + 1,
        "system, four exchanges, the question"
    );
}

/// A request that does not refer back is answered on its own: given the
/// sum before it, the phone's model answered "hey" with the sum again.
#[tokio::test]
async fn the_phone_model_answers_a_new_request_alone() {
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => Reply::ok(json!({"data": []})),
        _ => Reply::stamped(chat_text("An answer."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    d.pipeline.ask("tell me a fact", false).await;
    d.pipeline.ask("hey", false).await;
    let chats = srv.seen("/v1/llm/chat/completions");
    let messages = chats.last().unwrap().body["messages"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(messages, 2, "system, the request");
}

/// A failed turn says why in a code as well as in words: the UI offers the
/// model download, a retry or the consent switch from it.
#[tokio::test]
async fn errors_carry_a_code() {
    use pilotd::pipeline::ErrorCode;
    // Nothing listens: the model on the phone is not there.
    let d = local_daemon("http://127.0.0.1:9", 5);
    let r = d.pipeline.ask("write me a poem", false).await;
    assert_eq!(r.error, Some(ErrorCode::ModelUnavailable));
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["error"], "model-unavailable");
    assert_eq!(json["cards"][0]["code"], "model-unavailable");

    let loading = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => Reply::ok(json!({"data": []})),
        _ => Reply {
            status: 503,
            headers: vec![],
            body: json!({"error": {"message": "Loading model"}}),
            delay: Duration::ZERO,
        },
    })
    .await;
    let r = local_daemon(&loading.base, 5)
        .pipeline
        .ask("write me a poem", false)
        .await;
    assert_eq!(r.error, Some(ErrorCode::ModelLoading));

    let slow = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => Reply::ok(json!({"data": []})),
        _ => Reply {
            delay: Duration::from_secs(3),
            ..Reply::stamped(chat_text("Too late."), "device")
        },
    })
    .await;
    let r = local_daemon(&slow.base, 1)
        .pipeline
        .ask("write me a poem", false)
        .await;
    assert_eq!(r.error, Some(ErrorCode::Timeout));

    let srv = FakeHttp::start(|_: &common::Seen, _| panic!("no network without consent")).await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    d.live.lock().unwrap().consent.text_qa = false;
    let r = d.pipeline.ask("write me a poem", false).await;
    assert_eq!(r.error, Some(ErrorCode::ConsentNeeded));
}

#[tokio::test]
async fn lighthouse_scorer_drives_the_same_routing() {
    // Scorer: intent puts 0.9 on the second label (timer), the noul says
    // no, the score sits on "clear".
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/score" => {
            let n = req.body["label_token_ids"].as_array().unwrap().len();
            let probs: Vec<f64> = if n == 18 {
                (0..18)
                    .map(|i| if i == 1 { 0.9 } else { 0.1 / 17.0 })
                    .collect()
            } else if req.body["label_token_ids"] == json!([100, 101]) {
                vec![0.05, 0.95]
            } else if n == 5 {
                // The status question: none.
                vec![0.0, 0.0, 0.0, 0.0, 1.0]
            } else {
                vec![0.9, 0.08, 0.02]
            };
            Reply::ok(json!({"scores": [probs]}))
        }
        _ => panic!("unexpected {}", req.path),
    })
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    d.pipeline.set_backends((d.factory)("lighthouse").unwrap());
    let r = d.pipeline.ask("15 minute timer", false).await;
    assert_eq!(r.route, "handler");
    assert_eq!(log.all(), ["timer 900 None"]);
    let calls = srv.seen("/v1/score");
    assert_eq!(calls.len(), 14, "one score request per question");
    assert!(calls.iter().all(|c| c.body["apply_softmax"] == true));
    let eg = d.store.egress(0).unwrap();
    assert!(eg.iter().all(|e| e.provider == "lighthouse-score"));
}

#[tokio::test]
async fn cancel_marks_the_previous_turn_corrected() {
    let srv = FakeHttp::start(|req: &common::Seen, i| {
        assert_eq!(req.path, "/v1/jev");
        Reply::ok(if i == 0 {
            jev_reply(&[("alarm", 0.95)], 0.0, 0.1)
        } else {
            jev_reply(&[("cancel", 0.97)], 0.0, 0.0)
        })
    })
    .await;
    let d = daemon(&srv.base, &Arc::new(Log::default()), None);
    let first = d.pipeline.ask("alarm at 6", false).await;
    let r = d.pipeline.ask("no, cancel that", false).await;
    assert_eq!(text_of(&r.cards[0]), "Cancelled.");
    let decisions = d.store.decisions(0).unwrap();
    let prev = decisions.iter().find(|x| x.turn == first.turn).unwrap();
    assert_eq!(prev.outcome, "corrected");
}

/// Without pilot-voice the microphone fails at once with a code the UI can
/// hide voice by: nothing is stopped, heard or asked.
#[tokio::test]
async fn listening_without_pilot_voice_fails_at_once() {
    let srv = FakeHttp::start(|_: &common::Seen, _| panic!("nothing is asked")).await;
    let log = Arc::new(Log::default());
    let mut adapters = common::fake_adapters(&log);
    adapters.voice = Box::new(pilotd::adapters::Missing("voice"));
    let d = pilotd::daemon::build(pilotd::daemon::Options {
        config: common::config(&srv.base),
        data_dir: None,
        session: None,
        system: None,
        adapters: Some(adapters),
        credential: Some(pilotd::remote::Credential::None),
        now: || pilotd::localtime::LocalNow::fixed_utc(1_790_966_550),
    })
    .unwrap();
    let r = pilotd::daemon::listen_turn(&d.pipeline, &d.adapters, &d.offline).await;
    assert_eq!(r.error, Some(pilotd::pipeline::ErrorCode::VoiceUnavailable));
    assert!(log.all().is_empty(), "{:?}", log.all());
}

#[tokio::test]
async fn spoken_turns_use_voice_consent_and_are_spoken_back() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.9)], 0.9, 0.0),
        |_| Reply::us(chat_text("Helsinki.")),
    ))
    .await;
    let log = Arc::new(Log::default());
    let heard = Arc::new(std::sync::Mutex::new(vec![
        "set a timer for 2 minutes".to_owned(),
        "what is the capital of Finland".to_owned(),
        "what is the capital of Finland".to_owned(),
        String::new(),
        "!NoModel: getting speech recognition ready".to_owned(),
    ]));
    let d = pilotd::daemon::build(pilotd::daemon::Options {
        config: common::config(&srv.base),
        data_dir: None,
        session: None,
        system: None,
        adapters: Some(common::fake_adapters_hearing(&log, heard)),
        credential: Some(pilotd::remote::Credential::None),
        now: || pilotd::localtime::LocalNow::fixed_utc(1_790_966_550),
    })
    .unwrap();
    let listen = || pilotd::daemon::listen_turn(&d.pipeline, &d.adapters, &d.offline);

    // Voice cloud consent is off by default: a timer still works locally.
    let r = listen().await;
    assert_eq!(r.route, "no-voice-consent");
    assert_eq!(r.transcript.as_deref(), Some("set a timer for 2 minutes"));
    assert!(r.spoken);
    assert_eq!(text_of(&r.cards[0]), "Timer set for 2 minutes.");
    let r = listen().await;
    assert!(
        matches!(r.cards[0], Card::Offline { .. }),
        "no cloud without voice consent"
    );
    assert!(srv.seen.lock().unwrap().is_empty());

    d.live.lock().unwrap().consent.voice_cloud = true;
    let r = listen().await;
    assert_eq!(text_of(&r.cards[0]), "Helsinki.");
    let r = listen().await;
    assert_eq!(r.route, "no-speech");
    assert_eq!(
        d.pipeline.last().unwrap().route,
        "no-speech",
        "recorded as the last turn"
    );
    let chat = srv.seen("/v1/llm/chat/completions");
    let system = chat.last().unwrap().body["messages"][0]["content"].to_string();
    assert!(system.contains("speech recognition heard"), "{system}");
    // The first press with no speech model: it is being fetched.
    let r = listen().await;
    assert_eq!(r.route, "voice-model");
    assert!(text_of(&r.cards[0]).contains("one-time download"));

    // The privacy switch closes the microphone: pilot-voice is not asked.
    d.apply_privacy(true, None).await;
    let before = log.all().iter().filter(|l| *l == "voice listened").count();
    let r = listen().await;
    assert_eq!(r.route, "offline");
    assert_eq!(
        log.all().iter().filter(|l| *l == "voice listened").count(),
        before
    );
    let said: Vec<String> = log
        .all()
        .into_iter()
        .filter(|l| l.starts_with("say "))
        .collect();
    assert_eq!(
        said,
        [
            "say Timer set for 2 minutes.",
            "say Spoken questions stay on this phone. To ask anything else by voice, turn on spoken questions in Settings.",
            "say Helsinki.",
            "say I didn't hear anything.",
            "say Getting speech recognition ready: a one-time download of about 78 MB. Try the microphone again in a minute."
        ]
    );
    assert!(log.all().contains(&"speech stopped".to_owned()));
}

#[tokio::test]
async fn memory_is_kept_on_the_phone_and_used_as_context() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.95)], 0.9, 0.1),
        |_| Reply::us(chat_text("Anna would love that.")),
    ))
    .await;
    let log = Arc::new(Log::default());
    let d = daemon(&srv.base, &log, None);
    // Remembered with no model and no network.
    let r = d
        .pipeline
        .ask("Remember that my partner loves orchids", false)
        .await;
    assert_eq!(r.route, "memory");
    assert!(matches!(&r.cards[0], Card::Memory { action, facts, .. }
        if action == "remembered" && facts[0].fact == "my partner loves orchids"));
    assert!(srv.seen("/v1/jev").is_empty() && srv.seen("/v1/llm/chat/completions").is_empty());
    // Then part of what the model knows.
    d.pipeline.ask("what flowers should I buy?", false).await;
    let sent = &srv.seen("/v1/llm/chat/completions")[0].body;
    let turn = sent["messages"].as_array().unwrap().last().unwrap()["content"]
        .as_str()
        .unwrap();
    assert!(turn.contains("] my partner loves orchids"), "{turn}");
    // Listed, then forgotten by a word in it.
    let r = d
        .pipeline
        .ask("what do you remember about me?", false)
        .await;
    assert!(
        matches!(&r.cards[0], Card::Memory { action, facts, .. } if action == "list" && facts.len() == 1)
    );
    let r = d.pipeline.ask("forget about the orchids", false).await;
    assert!(matches!(&r.cards[0], Card::Memory { action, .. } if action == "forgotten"));
    let empty = d.store.memories().unwrap();
    assert!(empty.is_empty(), "{empty:?}");
}

#[test]
fn answers_carry_no_em_dashes() {
    use pilotd::pipeline::plain_punctuation;
    assert_eq!(
        plain_punctuation("Lighthouses \u{2014} towers with lights \u{2014} guide ships."),
        "Lighthouses, towers with lights, guide ships."
    );
    assert_eq!(plain_punctuation("Done\u{2014}fast"), "Done, fast");
    assert_eq!(
        plain_punctuation("A spaced \u{2013} aside"),
        "A spaced, aside"
    );
    assert_eq!(
        plain_punctuation("From 2019\u{2013}2024"),
        "From 2019\u{2013}2024"
    );
}

/// Stage one's routing for the phone's model: one intent at `p`.
fn one_intent(intent: &str, p: f64) -> Value {
    jev_reply(&[(intent, p), ("open_ended", 1.0 - p)], 0.1, 0.1)
}

/// The phone's narrow round looked a person up and asks which one: that
/// question is the answer, not a fresh start with the whole prompt (where
/// the same lookup was refused as "Already done this turn").
#[tokio::test]
async fn a_question_after_a_narrow_lookup_is_the_answer() {
    let srv = FakeHttp::start(|req: &common::Seen, i| match req.path.as_str() {
        "/v1/jev" => Reply::ok(one_intent("call", 0.9)),
        _ if i == 0 => Reply::stamped(
            chat_tool("contacts_lookup", r#"{"query": "Anna"}"#),
            "device",
        ),
        _ => Reply::stamped(chat_text("Which Anna?"), "device"),
    })
    .await;
    let d = common::phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    let r = d.pipeline.ask("ring Anna", false).await;
    assert_eq!(text_of(r.cards.last().unwrap()), "Which Anna?");
    assert_eq!(srv.seen("/v1/llm/chat/completions").len(), 2);
}

/// One action called from the whole prompt may be half the request: the
/// model gets another round. The narrow action's confirmation ends its turn.
#[tokio::test]
async fn only_the_narrow_action_ends_the_turn_at_once() {
    let srv = FakeHttp::start(|req: &common::Seen, i| match req.path.as_str() {
        "/v1/jev" => Reply::ok(one_intent("device_toggle", 0.5)),
        _ => Reply::stamped(
            match i {
                0 => chat_tool("device_toggle", r#"{"target": "wifi", "state": "off"}"#),
                1 => chat_tool(
                    "device_toggle",
                    r#"{"target": "bluetooth", "state": "off"}"#,
                ),
                _ => chat_text("Wi-Fi and Bluetooth are off."),
            },
            "device",
        ),
    })
    .await;
    let log = Arc::new(Log::default());
    let d = common::phone_model_daemon(&srv.base, &log);
    let r = d.pipeline.ask("turn off wifi and bluetooth", false).await;
    assert_eq!(
        text_of(r.cards.last().unwrap()),
        "Wi-Fi and Bluetooth are off."
    );
    assert_eq!(log.all(), ["toggle Wifi false", "toggle Bluetooth false"]);

    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/jev" => Reply::ok(one_intent("device_toggle", 0.9)),
        _ => Reply::stamped(
            chat_tool("device_toggle", r#"{"target": "wifi", "state": "off"}"#),
            "device",
        ),
    })
    .await;
    let d = common::phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    d.pipeline.ask("turn off wifi", false).await;
    assert_eq!(srv.seen("/v1/llm/chat/completions").len(), 1);
}

/// The narrow prompt carries the last exchange: "make a note of that" is
/// about the answer before it.
#[tokio::test]
async fn the_narrow_prompt_knows_the_last_answer() {
    let srv = FakeHttp::start(|req: &common::Seen, i| match req.path.as_str() {
        "/v1/jev" if i == 0 => Reply::ok(jev_reply(&[("open_ended", 0.9)], 0.9, 0.1)),
        "/v1/jev" => Reply::ok(one_intent("note", 0.9)),
        _ if i == 0 => Reply::stamped(chat_text("Tokyo."), "device"),
        _ => Reply::stamped(chat_tool("notes_create", r#"{"text": "Tokyo"}"#), "device"),
    })
    .await;
    let d = common::phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    d.pipeline.ask("what is the capital of japan", false).await;
    d.pipeline.ask("make a note of that", false).await;
    let narrow = &srv.seen("/v1/llm/chat/completions")[1].body["messages"];
    let texts: Vec<&str> = narrow
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["content"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(texts.len(), 4, "{texts:?}");
    assert_eq!(texts[1], "what is the capital of japan");
    assert!(texts[2].starts_with("Tokyo."), "{texts:?}");
    assert!(texts[3].ends_with("make a note of that"), "{texts:?}");
}

/// After ACTION the tools round asks something back: that question is the
/// answer. With nothing done and nothing asked, the answer before ACTION
/// stands.
#[tokio::test]
async fn a_question_after_action_beats_the_answer_before_it() {
    for (after, shown) in [
        ("Which note should it go in?", "Which note should it go in?"),
        ("Sorry, I have no tool for that.", "Tokyo is the capital."),
    ] {
        let srv = FakeHttp::start(move |req: &common::Seen, i| match req.path.as_str() {
            "/v1/jev" => Reply::ok(jev_reply(&[("open_ended", 0.9)], 0.9, 0.1)),
            _ if i == 0 => Reply::stamped(chat_text("Tokyo is the capital.\nACTION"), "device"),
            _ => Reply::stamped(chat_text(after), "device"),
        })
        .await;
        let d = common::phone_model_daemon(&srv.base, &Arc::new(Log::default()));
        let r = d.pipeline.ask("capital of japan, noted", false).await;
        assert_eq!(text_of(r.cards.last().unwrap()), shown);
    }
}

/// The phone's model is held to a phone's length in words, not in a tool
/// call; a call cut off at the limit is not run.
#[tokio::test]
async fn the_phone_caps_words_not_tool_calls() {
    let srv = FakeHttp::start(|req: &common::Seen, i| match req.path.as_str() {
        "/v1/jev" => Reply::ok(jev_reply(&[("open_ended", 0.9)], 0.9, 0.1)),
        _ if i == 0 => Reply::stamped(chat_text("ACTION"), "device"),
        _ => {
            let mut cut = chat_tool("notes_create", r#"{"text": "milk, eggs"}"#);
            cut["choices"][0]["finish_reason"] = json!("length");
            Reply::stamped(cut, "device")
        }
    })
    .await;
    let log = Arc::new(Log::default());
    let d = common::phone_model_daemon(&srv.base, &log);
    let r = d.pipeline.ask("a long shopping list, noted", false).await;
    let chats = srv.seen("/v1/llm/chat/completions");
    assert_eq!(chats[0].body["max_completion_tokens"], 400);
    assert_eq!(chats[1].body["max_completion_tokens"], 1024);
    assert!(
        matches!(r.cards.last(), Some(Card::Error { .. })),
        "{:?}",
        r.cards
    );
    assert!(log.all().is_empty(), "{:?}", log.all());
}

/// A weather intent the router is unsure of does not keep the web out of
/// a question that needs it.
#[tokio::test]
async fn an_unsure_weather_intent_does_not_block_the_web() {
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/jev" => Reply::ok(json!({"answers": {
            "intent": {"probabilities": {"weather": 0.26, "open_ended": 0.24}, "confidence": 0.26},
            "needs_generation": {"noul": 0.9},
            "needs_web": {"noul": 0.9}, "several": {"noul": 0.0}, "reasoning": {"noul": 0.0}, "place_plan": {"noul": 0.0}, "dated": {"noul": 0.0}, "clock": {"noul": 0.0}, "emergency": {"noul": 0.0}, "recall": {"noul": 0.0}, "followup": {"noul": 0.0}, "refers": {"noul": 0.0}, "status": {"probabilities": {"none": 1.0}},
            "ambiguity": {"score": 0.1, "confidence": 0.9}
        }})),
        "/v1/search" => Reply::ok(json!({"items": [
            {"title": "Final", "url": "https://example.com/final", "description": "Kerry won."}
        ]})),
        _ => Reply::stamped(chat_text("Kerry won."), "device"),
    })
    .await;
    let d = common::phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    d.pipeline.ask("who won the all-ireland final", false).await;
    assert_eq!(srv.seen("/v1/search").len(), 1);
}

/// Remembered facts are ranked on the phone against the words as said,
/// not as redacted for the router ("Siobhan" became "<NAME>", which no
/// fact mentions).
#[tokio::test]
async fn facts_are_ranked_against_the_words_as_said() {
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => {
            let n = req.body["input"].as_array().map_or(0, Vec::len);
            Reply::ok(json!({"data": (0..n).map(|_| json!({"embedding": [1.0, 0.5]})).collect::<Vec<_>>()}))
        }
        _ => Reply::stamped(chat_text("Something with orchids."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    for i in 0..9 {
        d.pipeline
            .ask(&format!("Remember that fact {i} is true"), false)
            .await;
    }
    d.pipeline
        .ask("Remember that Siobhan loves orchids", false)
        .await;
    d.pipeline.ask("what should I get for Siobhan", false).await;
    let queries: Vec<String> = srv
        .seen("/v1/embeddings")
        .iter()
        .flat_map(|s| s.body["input"].as_array().cloned().unwrap_or_default())
        .filter_map(|v| v.as_str().map(str::to_owned))
        .filter(|t| t.starts_with("query: "))
        .collect();
    assert!(
        queries.contains(&"query: what should I get for Siobhan".to_owned()),
        "{queries:?}"
    );
}

/// The phone's model reads the first four results: an answer's sources
/// are among those, not a page it never saw.
#[tokio::test]
async fn sources_are_pages_the_phone_read() {
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/jev" => Reply::ok(json!({"answers": {
            "intent": {"probabilities": {"open_ended": 0.9}, "confidence": 0.9},
            "needs_generation": {"noul": 0.9},
            "needs_web": {"noul": 0.9}, "several": {"noul": 0.0}, "reasoning": {"noul": 0.0}, "place_plan": {"noul": 0.0}, "dated": {"noul": 0.0}, "clock": {"noul": 0.0}, "emergency": {"noul": 0.0}, "recall": {"noul": 0.0}, "followup": {"noul": 0.0}, "refers": {"noul": 0.0}, "status": {"probabilities": {"none": 1.0}},
            "ambiguity": {"score": 0.1, "confidence": 0.9}
        }})),
        "/v1/search" => Reply::ok(json!({"items": (1..=5).map(|i| json!({
            "title": format!("Result {i}"),
            "url": format!("https://site{i}.example/page"),
            "description": "Kerry won."
        })).collect::<Vec<_>>()})),
        _ => Reply::stamped(chat_text("Kerry won, says site5 and site1."), "device"),
    })
    .await;
    let d = common::phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    let r = d.pipeline.ask("who won the all-ireland final", false).await;
    let Some(Card::Answer { sources, .. }) = r.cards.last() else {
        panic!("{:?}", r.cards)
    };
    let sites: Vec<&str> = sources.iter().map(|s| s.site.as_str()).collect();
    assert_eq!(sites, ["site1.example"]);
}

/// A second warm-up while one runs returns at once and says so: its
/// caller then leaves the loading state to the first.
#[tokio::test]
async fn a_second_warm_up_says_it_did_not_run() {
    let srv = FakeHttp::start(|req: &common::Seen, _| match req.path.as_str() {
        "/v1/embeddings" => Reply {
            delay: Duration::from_millis(300),
            ..Reply::ok(json!({"data": []}))
        },
        _ => Reply::stamped(chat_text("."), "device"),
    })
    .await;
    let d = local_daemon(&srv.base, 5);
    let (first, second) = tokio::join!(d.pipeline.warm(), d.pipeline.warm());
    assert_eq!((first, second), (true, false));
}

/// The meaning finds two things asked, each likely: not one sure action,
/// so not the narrow round that ends at its confirmation.
#[tokio::test]
async fn two_likely_intents_are_not_one_narrow_action() {
    let srv = FakeHttp::start(|req: &common::Seen, i| match req.path.as_str() {
        "/v1/embeddings" => {
            let data: Vec<Value> = req.body["input"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| {
                    let t = t.as_str().unwrap();
                    // Bluetooth's toggle at 0.68, a settings page at 0.32.
                    let v = if t.starts_with("query: ") || t.starts_with("passage: device toggle") {
                        [1.0, 0.0]
                    } else if t.starts_with("passage: settings page") {
                        [0.986, 0.1667]
                    } else {
                        [0.0, 1.0]
                    };
                    json!({"embedding": v})
                })
                .collect();
            Reply::ok(json!({"data": data}))
        }
        _ => Reply::stamped(
            match i {
                0 => chat_tool(
                    "device_toggle",
                    r#"{"target": "bluetooth", "state": "off"}"#,
                ),
                1 => chat_tool("settings_open", r#"{"page": "display"}"#),
                _ => chat_text("Bluetooth is off and the display settings are open."),
            },
            "device",
        ),
    })
    .await;
    let log = Arc::new(Log::default());
    let d = local_daemon_logged(&srv.base, 5, &log);
    let r = d
        .pipeline
        .ask("turn off bluetooth and open the display settings", false)
        .await;
    assert_eq!(
        text_of(r.cards.last().unwrap()),
        "Bluetooth is off and the display settings are open."
    );
    assert_eq!(
        log.all(),
        [
            "toggle Bluetooth false",
            "settings system_settings/look_and_feel/display"
        ]
    );
}

/// A message to answer in words goes to the phone's model as written, with
/// nothing to copy into the answer: LFM2.5 answered "hey" with its example
/// about Australia, the date in front of the message, and the word ACTION.
#[tokio::test]
async fn the_phone_model_reads_a_message_as_written() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.9)], 0.9, 0.1),
        |_| Reply::stamped(chat_text("Hi! What can I do for you?"), "device"),
    ))
    .await;
    let d = phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    let r = d.pipeline.ask("hey", false).await;
    assert_eq!(
        text_of(r.cards.last().unwrap()),
        "Hi! What can I do for you?"
    );
    let chats = srv.seen("/v1/llm/chat/completions");
    let messages = chats[0].body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(messages[1]["content"], "hey");
    let system = messages[0]["content"].as_str().unwrap();
    assert!(
        !system.contains("ACTION") && !system.contains("FOLLOWUPS"),
        "{system}"
    );
}

/// After ACTION, the answer before it stays on screen while the tools'
/// round runs: no stage over it, and that round's words are not shown.
#[tokio::test]
async fn the_answer_before_action_stays_on_screen() {
    let srv = FakeHttp::start(move |req: &common::Seen, i| match req.path.as_str() {
        "/v1/jev" => Reply::ok(jev_reply(&[("open_ended", 0.9)], 0.9, 0.1)),
        _ if i == 0 => Reply::stamped(chat_text("Tokyo is the capital.\nACTION"), "device"),
        _ => Reply::stamped(chat_text("Sorry, I have no tool for that."), "device"),
    })
    .await;
    let d = common::phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    d.pipeline.set_progress(tx);
    let r = d.pipeline.ask("capital of japan, noted", false).await;
    assert_eq!(text_of(r.cards.last().unwrap()), "Tokyo is the capital.");
    let mut stages = Vec::new();
    while let Ok(p) = rx.try_recv() {
        let p: serde_json::Value = serde_json::from_str(&p).unwrap();
        stages.push(p["stage"].as_str().unwrap().to_owned());
    }
    assert_eq!(
        stages
            .iter()
            .filter(|s| *s == "thinking" || *s == "writing")
            .count(),
        1,
        "{stages:?}"
    );
}

/// A question in a language the phone's model cannot read is answered by
/// saying so, without the model: it called "Dia duit" Dutch.
#[tokio::test]
async fn a_question_the_phone_model_cannot_read_is_said_so() {
    let srv = FakeHttp::start(route_server(
        jev_reply(&[("open_ended", 0.9)], 0.9, 0.1),
        |_| {
            Reply::stamped(
                chat_text("Is é príomhchathair na hAstráile agus an t-úrshtach."),
                "device",
            )
        },
    ))
    .await;
    let d = phone_model_daemon(&srv.base, &Arc::new(Log::default()));
    let r = d
        .pipeline
        .ask("Cad é príomhchathair na hAstráile?", false)
        .await;
    assert!(
        text_of(r.cards.last().unwrap()).contains("Gaeilge"),
        "{:?}",
        r.cards
    );
    assert!(srv.seen("/v1/llm/chat/completions").is_empty());
}
