//! Squawk, driven by real clicks in a headless window.
//!
//! No voice service is read and no sound is made: each test hands the
//! section the readings it would have read and the clips it would have
//! fetched, and a stand-in player records what it was asked to play. Every
//! text is invented.

use std::cell::RefCell;
use std::rc::Rc;

use galata_controlroom_core::secrets::VOICE_TOKEN_NAME;
use galata_controlroom_core::squawk::{State, Topic};
use galata_controlroom_core::voice::{Clip, Entry, Health, Model, Reading, Today, VoiceError};
use gpui_kit::{AppContext, Entity, Task, TestAppContext, WindowHandle, base::Root};

use crate::Core;
use crate::player::Player;
use crate::room::{Room, Section};
use crate::squawk::Squawk;
use crate::ui_tests::{click, open, shown};

const NOW: u64 = 1_800_000_000_000;
const MINUTE: u64 = 60_000;

/// What the stand-in player was asked, and what it reports.
#[derive(Default)]
struct Heard {
    /// Every call, in order: `play 3 @1.0`, `stop`, `pause`.
    calls: Vec<String>,
    /// How far the clip is, and whether it has ended.
    at: Option<(u64, bool)>,
}

struct StandIn(Rc<RefCell<Heard>>);

impl Player for StandIn {
    fn play(&mut self, clip: &[u8], volume: f32) -> Result<(), String> {
        let mut heard = self.0.borrow_mut();
        // The stand-in clip of entry N is N bytes of N.
        heard.calls.push(format!("play {} @{volume}", clip.len()));
        heard.at = Some((0, false));
        Ok(())
    }
    fn stop(&mut self) {
        let mut heard = self.0.borrow_mut();
        heard.calls.push("stop".into());
        heard.at = None;
    }
    fn pause(&mut self) {
        self.0.borrow_mut().calls.push("pause".into());
    }
    fn resume(&mut self) {
        self.0.borrow_mut().calls.push("resume".into());
    }
    fn set_volume(&mut self, volume: f32) {
        self.0.borrow_mut().calls.push(format!("volume {volume}"));
    }
    fn at(&self) -> Option<(u64, bool)> {
        self.0.borrow().at
    }
}

struct Stage {
    window: WindowHandle<Root>,
    room: Entity<Room>,
    view: Entity<Squawk>,
    heard: Rc<RefCell<Heard>>,
    /// The movers the section asked the service for.
    movers: Rc<RefCell<Vec<u8>>>,
    dir: tempfile::TempDir,
}

/// The window with Squawk showing, a stand-in player, and a stand-in voice
/// service that holds every clip but entry 99's.
fn stage(cx: &mut TestAppContext) -> Stage {
    let (window, room, dir) = open(cx);
    let heard: Rc<RefCell<Heard>> = Rc::default();
    let movers: Rc<RefCell<Vec<u8>>> = Rc::default();
    let (player, asked) = (heard.clone(), movers.clone());
    let view = cx
        .update_window(window.into(), |_, _, cx| {
            let view = room.read(cx).squawk_view();
            view.update(cx, |view, _| {
                view.set_player(Box::new(StandIn(player)));
                view.stand_in(
                    Rc::new(|seq, _| {
                        Task::ready(if seq == 99 {
                            Err(VoiceError::Gone)
                        } else {
                            Ok(vec![seq as u8; seq as usize])
                        })
                    }),
                    Rc::new(move |n, _| {
                        asked.borrow_mut().push(n);
                        Task::ready(Ok(n))
                    }),
                    Rc::new(|| NOW),
                );
            });
            room.update(cx, |room, cx| room.show(Section::Squawk, cx));
            view
        })
        .unwrap();
    let stage = Stage {
        window,
        room,
        view,
        heard,
        movers,
        dir,
    };
    // A first, empty reading: what arrives after it is live.
    stage.read(cx, vec![]);
    stage
}

fn entry(seq: u64, topic: Topic) -> Entry {
    Entry {
        seq,
        topic,
        kind: "example".into(),
        time_ms: NOW,
        text: format!("text {seq}"),
        script: format!("script {seq}"),
        speak: true,
        clip: Some(Clip { ms: 4000 }),
    }
}

fn health(language: &str, unrecognised: u64) -> Health {
    Health {
        voice_model: Model {
            state: "ready".into(),
        },
        language_model: Model {
            state: language.into(),
        },
        today: Today {
            fallbacks: 2,
            unrecognised,
            failed_renders: 0,
        },
    }
}

impl Stage {
    fn update<T>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Squawk, &mut gpui_kit::Context<Squawk>) -> T,
    ) -> T {
        let view = self.view.clone();
        let out = cx
            .update_window(self.window.into(), |_, _, cx| view.update(cx, f))
            .unwrap();
        cx.run_until_parked();
        out
    }

    /// Hand the section what a read of the feed returned.
    fn read(&self, cx: &mut TestAppContext, entries: Vec<Entry>) {
        self.update(cx, |view, cx| {
            view.reading(
                Reading {
                    entries,
                    health: None,
                    problem: None,
                },
                cx,
            )
        });
    }

    fn fail(&self, cx: &mut TestAppContext, problem: VoiceError) {
        self.update(cx, |view, cx| {
            view.reading(
                Reading {
                    entries: vec![],
                    health: None,
                    problem: Some(problem),
                },
                cx,
            )
        });
    }

    /// The playing clip has ended.
    fn end(&self, cx: &mut TestAppContext) {
        self.heard.borrow_mut().at = Some((4000, true));
        self.update(cx, |view, cx| view.tick(cx));
    }

    fn state(&self, cx: &mut TestAppContext, seq: u64) -> State {
        self.update(cx, |view, _| view.rules().item(seq).unwrap().state)
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.heard.borrow_mut().calls)
    }

    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        click(cx, self.window, id);
    }

    fn shown(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        shown(cx, self.window, id)
    }

    fn file(&self) -> serde_json::Value {
        serde_json::from_str(
            &std::fs::read_to_string(self.dir.path().join("settings.json")).unwrap_or("{}".into()),
        )
        .unwrap()
    }
}

#[gpui_kit::test]
fn a_clip_is_handed_to_the_player_while_algos_is_showing(cx: &mut TestAppContext) {
    let s = stage(cx);
    cx.update_window(s.window.into(), |_, _, cx| {
        s.room.update(cx, |room, cx| room.show(Section::Algos, cx))
    })
    .unwrap();
    assert!(!s.shown(cx, "squawk"), "Algos is showing");
    s.read(cx, vec![entry(3, Topic::Algos)]);
    assert_eq!(
        s.calls(),
        vec!["play 3 @1"],
        "entry 3's clip, fetched and played"
    );
    assert_eq!(s.state(cx, 3), State::Speaking);
    // The player reports progress, then the end.
    s.heard.borrow_mut().at = Some((1500, false));
    s.update(cx, |view, cx| view.tick(cx));
    assert_eq!(
        s.update(cx, |view, _| view.rules().playing().unwrap().at_ms),
        1500
    );
    s.end(cx);
    assert_eq!(s.state(cx, 3), State::Spoken);
    // The footer states the voice service's connection apart from galata-markets'.
    assert!(s.shown(cx, "voice-status") && s.shown(cx, "markets-status"));
    assert_eq!(s.update(cx, |view, _| view.status()), "voice live");
}

#[gpui_kit::test]
fn squawk_is_a_section_beside_algos(cx: &mut TestAppContext) {
    let s = stage(cx);
    assert!(s.shown(cx, "squawk") && s.shown(cx, "sq-speaking") && s.shown(cx, "voice-service"));
    assert_eq!(
        (Section::Algos.name(), Section::Squawk.name()),
        ("Algos", "Squawk")
    );
}

#[gpui_kit::test]
fn each_topic_has_a_switch_and_mute_all_restores_them(cx: &mut TestAppContext) {
    let s = stage(cx);
    s.click(cx, "topic-book");
    assert!(!s.update(cx, |view, _| view.rules().is_on(Topic::Book)));
    // Remembered: the settings file holds the switch.
    assert_eq!(s.file()["squawk"]["off"], serde_json::json!(["book"]));
    s.read(cx, vec![entry(1, Topic::Book)]);
    assert_eq!((s.state(cx, 1), s.calls().len()), (State::TopicOff, 0));

    s.click(cx, "mute-all");
    assert!(s.update(cx, |view, _| {
        Topic::ALL.into_iter().all(|t| !view.rules().is_on(t))
    }));
    s.read(cx, vec![entry(2, Topic::Risk)]);
    assert_eq!(
        (s.state(cx, 2), s.calls().len()),
        (State::TopicOff, 0),
        "listed, not played"
    );
    s.click(cx, "mute-all");
    let on = s.update(cx, |view, _| Topic::ALL.map(|t| view.rules().is_on(t)));
    assert_eq!(on, [true, true, false, true, true], "book stays off");

    for (id, topic) in [
        ("topic-risk", Topic::Risk),
        ("topic-markets", Topic::Markets),
        ("topic-ops", Topic::Ops),
        ("topic-algos", Topic::Algos),
    ] {
        s.click(cx, id);
        assert!(!s.update(cx, |view, _| view.rules().is_on(topic)), "{id}");
    }
    s.click(cx, "topic-book");
    assert!(s.update(cx, |view, _| view.rules().is_on(Topic::Book)));
}

#[gpui_kit::test]
fn the_speaking_panels_controls_each_do_their_one_thing(cx: &mut TestAppContext) {
    let s = stage(cx);
    s.read(
        cx,
        vec![
            entry(1, Topic::Ops),
            entry(2, Topic::Algos),
            entry(3, Topic::Algos),
        ],
    );
    assert_eq!(s.calls(), vec!["play 1 @1"]);

    s.click(cx, "sq-pause");
    assert_eq!(s.calls(), vec!["pause"]);
    s.click(cx, "sq-pause");
    assert_eq!(s.calls(), vec!["resume"]);

    s.click(cx, "sq-skip");
    assert_eq!(s.calls(), vec!["stop", "play 2 @1"]);
    assert_eq!(s.state(cx, 1), State::Skipped);

    s.click(cx, "sq-clear");
    assert_eq!(
        (s.state(cx, 3), s.calls().len()),
        (State::Skipped, 0),
        "what plays, plays on"
    );

    s.click(cx, "sq-volume-down");
    assert_eq!(s.calls(), vec!["volume 0.9"]);
    s.click(cx, "sq-volume-up");
    assert_eq!(s.calls(), vec!["volume 1"]);
    s.click(cx, "sq-volume-down");
    assert_eq!(s.file()["squawk"]["volume"], 90, "the volume is remembered");
    s.calls();

    s.click(cx, "sq-mute");
    assert_eq!(s.calls(), vec!["volume 0"]);
    s.end(cx);
    // Muted, a clip passes as if heard.
    s.read(cx, vec![entry(4, Topic::Algos)]);
    assert_eq!(
        (s.state(cx, 4), s.calls()),
        (State::Spoken, vec!["stop".to_string()])
    );
    s.click(cx, "sq-mute");

    // Previous replays the entry before; Back to live returns.
    assert!(!s.shown(cx, "sq-live") && !s.shown(cx, "sq-replaying"));
    s.click(cx, "sq-previous");
    assert_eq!(s.calls(), vec!["play 3 @0.9"]);
    assert!(
        s.shown(cx, "sq-live") && s.shown(cx, "sq-replaying"),
        "the section says it is replaying"
    );
    s.read(cx, vec![entry(5, Topic::Algos)]);
    assert_eq!(s.state(cx, 5), State::Next, "arrivals wait during a replay");
    s.click(cx, "sq-live");
    assert_eq!(s.calls(), vec!["stop", "play 5 @0.9"]);
}

#[gpui_kit::test]
fn the_list_shows_todays_entries_and_a_chosen_one_is_replayed(cx: &mut TestAppContext) {
    let s = stage(cx);
    let mut unspoken = entry(2, Topic::Markets);
    unspoken.speak = false;
    unspoken.clip = None;
    let mut yesterday = entry(1, Topic::Markets);
    yesterday.time_ms = NOW - 30 * 60 * MINUTE;
    yesterday.speak = false;
    yesterday.clip = None;
    s.read(cx, vec![yesterday, unspoken, entry(3, Topic::Risk)]);
    s.end(cx);
    // Entry 99 passes with the sound muted: listed as spoken, never fetched.
    s.click(cx, "sq-mute");
    s.read(cx, vec![entry(99, Topic::Ops)]);
    s.click(cx, "sq-mute");
    assert!(s.shown(cx, "entry-2") && s.shown(cx, "entry-3") && s.shown(cx, "entry-99"));
    assert!(
        !s.shown(cx, "entry-1"),
        "yesterday's entry is not in today's list"
    );
    assert_eq!(
        (s.state(cx, 2), s.state(cx, 3)),
        (State::Unspoken, State::Spoken)
    );
    s.calls();

    // Choosing a spoken entry replays it.
    s.click(cx, "entry-3");
    assert_eq!(s.calls(), vec!["play 3 @1"]);
    assert_eq!(s.state(cx, 3), State::Replaying);
    s.end(cx);
    s.calls();

    // An entry that was never spoken has no clip, and says so.
    s.click(cx, "entry-2");
    assert!(s.calls().is_empty() && s.shown(cx, "sq-message"));

    // A clip the service no longer holds: said, and nothing played.
    s.end(cx);
    s.click(cx, "entry-99");
    assert_eq!(
        s.update(cx, |view, _| view.rules().message().map(str::to_string))
            .as_deref(),
        Some("That clip is no longer kept.")
    );
    assert!(s.calls().iter().all(|c| !c.starts_with("play")));
    assert_eq!(s.state(cx, 99), State::NoClip);
}

#[gpui_kit::test]
fn after_a_gap_a_notice_says_what_was_missed_until_dismissed(cx: &mut TestAppContext) {
    let s = stage(cx);
    // The service could not be reached, then answers with what arrived.
    s.fail(cx, VoiceError::Unreachable);
    assert!(s.shown(cx, "sq-stale"), "the list is marked as last read");
    assert_eq!(s.update(cx, |view, _| view.status()), "voice not answering");
    let mut old_risk = entry(1, Topic::Risk);
    old_risk.time_ms = NOW - 20 * MINUTE;
    let mut fresh_risk = entry(4, Topic::Risk);
    fresh_risk.time_ms = NOW - 2 * MINUTE;
    s.read(
        cx,
        vec![
            old_risk,
            entry(2, Topic::Markets),
            entry(3, Topic::Book),
            fresh_risk,
        ],
    );
    assert_eq!(
        s.calls(),
        vec!["play 4 @1"],
        "only the fresh risk alert is spoken"
    );
    assert!(s.shown(cx, "sq-notice") && !s.shown(cx, "sq-stale"));
    assert_eq!(
        s.update(cx, |view, _| view.rules().notice().unwrap().missed),
        [1, 1, 1, 0, 0]
    );
    assert_eq!(s.state(cx, 2), State::Missed);
    s.click(cx, "sq-notice-dismiss");
    assert!(!s.shown(cx, "sq-notice"));
    s.read(cx, vec![entry(5, Topic::Algos)]);
    assert!(!s.shown(cx, "sq-notice"), "not shown again for that gap");
}

#[gpui_kit::test]
fn the_voice_service_panel_says_how_it_stands(cx: &mut TestAppContext) {
    let s = stage(cx);
    assert!(!s.shown(cx, "voice-unread"));
    s.update(cx, |view, cx| {
        view.set_health(health("not_ready", 1), 3);
        cx.notify();
    });
    assert!(
        s.shown(cx, "voice-unread"),
        "one message could not be read out"
    );
    // The language model being down stops nothing: a clip still plays.
    s.read(cx, vec![entry(1, Topic::Markets)]);
    assert_eq!(s.calls(), vec!["play 1 @1"]);
    s.update(cx, |view, cx| {
        view.set_health(health("ready", 0), 3);
        cx.notify();
    });
    assert!(!s.shown(cx, "voice-unread"));

    // Refused, and unreachable, are each said; the list is kept.
    s.fail(cx, VoiceError::TokenRefused);
    assert_eq!(s.update(cx, |view, _| view.status()), "voice token refused");
    assert!(s.shown(cx, "entry-1") && s.shown(cx, "sq-stale"));
    s.fail(cx, VoiceError::Unreachable);
    assert_eq!(s.update(cx, |view, _| view.status()), "voice not answering");
    assert!(s.shown(cx, "entry-1"));
}

#[gpui_kit::test]
fn without_a_voice_service_squawk_says_so_and_offers_settings(cx: &mut TestAppContext) {
    let s = stage(cx);
    s.update(cx, |view, cx| {
        view.not_connected();
        cx.notify();
    });
    assert!(s.shown(cx, "voice-not-set"));
    assert_eq!(s.update(cx, |view, _| view.status()), "voice not set");
    s.click(cx, "voice-open-settings");
    let settings = cx
        .update_window(s.window.into(), |_, _, cx| s.room.read(cx).settings_view())
        .unwrap();
    assert!(settings.is_some(), "the settings page is open");
}

#[gpui_kit::test]
fn settings_keep_the_voice_address_in_the_file_the_token_in_the_keychain_and_the_choice_at_the_service(
    cx: &mut TestAppContext,
) {
    let s = stage(cx);
    s.click(cx, "settings");
    let settings = cx
        .update_window(s.window.into(), |_, _, cx| s.room.read(cx).settings_view())
        .unwrap()
        .expect("settings are open");
    cx.update_window(s.window.into(), |_, window, cx| {
        settings.update(cx, |view, cx| {
            view.set_voice_text("http://example.com:8795", "v0ice", window, cx);
            view.click_save_voice(window, cx);
            assert!(
                view.voice_message().unwrap().starts_with("Not saved"),
                "plain http to a public name"
            );
            assert_eq!(
                Core::get(cx).secrets.get(VOICE_TOKEN_NAME).unwrap(),
                None,
                "nothing kept of a refused address"
            );
            view.set_voice_text("http://100.64.0.7:8795", "v0ice", window, cx);
            view.click_save_voice(window, cx);
            assert_eq!(
                view.voice_message().as_deref(),
                Some("Saved. The token is in the keychain.")
            );
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(s.window.into(), |_, _, cx| {
        assert_eq!(
            Core::get(cx)
                .secrets
                .get(VOICE_TOKEN_NAME)
                .unwrap()
                .as_deref(),
            Some("v0ice")
        );
        assert_eq!(
            Core::get(cx)
                .voice_url
                .as_ref()
                .map(|u| u.to_string())
                .as_deref(),
            Some("http://100.64.0.7:8795")
        );
    })
    .unwrap();
    let text = std::fs::read_to_string(s.dir.path().join("settings.json")).unwrap();
    assert!(text.contains("http://100.64.0.7:8795"), "{text}");
    assert!(
        !text.contains("v0ice") && !text.to_lowercase().contains("token"),
        "{text}"
    );
    assert!(
        !text.contains("markets_url\": \"http"),
        "galata-markets is not touched: {text}"
    );

    // Three or five movers: the choice goes to the voice service.
    s.update(cx, |view, cx| {
        view.stand_in_again(cx);
    });
    assert!(
        s.shown(cx, "movers-5") && s.shown(cx, "remove-voice"),
        "the saved panel"
    );
    s.click(cx, "movers-5");
    assert_eq!(*s.movers.borrow(), vec![5]);
    assert_eq!(s.update(cx, |view, _| view.movers()), Some(5));
    s.click(cx, "movers-3");
    assert_eq!(*s.movers.borrow(), vec![5, 3]);
}
