//! Settings: where galata-markets answers, and its token; and, apart from
//! it, where the voice service answers, its own token, and how many movers
//! a market update names.
//!
//! Each address is remembered in the app's settings file. Each token is
//! kept in the macOS Keychain, never in a file, and is not shown again
//! after saving.

use galata_controlroom_core::address::Address;
use galata_controlroom_core::secrets::{MARKETS_TOKEN_NAME, VOICE_TOKEN_NAME};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, SharedString, TestSupportExt, Window, div, px,
};

use crate::Core;
use crate::theme::{MONO, Palette};
use crate::ui;

/// What the page says about galata-markets.
pub const MARKETS_NOTE: &str = "Everything the control room shows comes from galata-markets, and every switch is a request to it. Connect it here with its address and the controlboard client's token, the one galata-desk uses. The token is kept in the macOS Keychain, never in a file, and is not shown again after saving.";

/// What the page says about the voice service.
pub const VOICE_NOTE: &str = "Squawk plays the clips the voice service makes of the watcher's messages. It is a service of its own, with a token of its own; nothing about an algo is sent to it. The token is kept in the macOS Keychain, never in a file.";

pub enum SettingsEvent {
    /// Read galata-markets at this address from now on, or nowhere.
    Markets(Option<Address>),
    /// Read the voice service at this address from now on, or nowhere.
    Voice(Option<Address>),
    /// A market update names this many movers: three or five.
    Movers(u8),
    Done,
}

pub struct Settings {
    url: Entity<InputState>,
    token: Entity<InputState>,
    token_saved: bool,
    message: Option<(SharedString, bool)>,
    voice_url: Entity<InputState>,
    voice_token: Entity<InputState>,
    voice_token_saved: bool,
    voice_message: Option<(SharedString, bool)>,
    /// How many movers a market update names, as the voice service says;
    /// `None` when it has not said.
    movers: Option<u8>,
}

impl EventEmitter<SettingsEvent> for Settings {}

impl Settings {
    pub fn new(movers: Option<u8>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let core = Core::get(cx);
        let voice_saved = core
            .voice_url
            .as_ref()
            .map(|u| u.to_string())
            .unwrap_or_default();
        let voice_token_saved = matches!(core.secrets.get(VOICE_TOKEN_NAME), Ok(Some(_)));
        let saved = core
            .markets_url
            .as_ref()
            .map(|u| u.to_string())
            .unwrap_or_default();
        let token_saved = matches!(core.secrets.get(MARKETS_TOKEN_NAME), Ok(Some(_)));
        let url = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://100.64.0.1:8780")
                .default_value(saved)
        });
        let token = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Token")
        });
        let voice_url = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://100.64.0.1:8795")
                .default_value(voice_saved)
        });
        let voice_token = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Token")
        });
        Self {
            url,
            token,
            token_saved,
            message: None,
            voice_url,
            voice_token,
            voice_token_saved,
            voice_message: None,
            movers,
        }
    }

    fn say_voice(&mut self, text: impl Into<SharedString>, problem: bool, cx: &mut Context<Self>) {
        self.voice_message = Some((text.into(), problem));
        cx.notify();
    }

    fn save_voice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = match Address::parse(&self.voice_url.read(cx).value()) {
            Ok(url) => url,
            Err(e) => return self.say_voice(format!("Not saved: {e}"), true, cx),
        };
        let token = self.voice_token.read(cx).value().trim().to_string();
        if token.is_empty() && !self.voice_token_saved {
            return self.say_voice("Not saved: enter the voice service's token.", true, cx);
        }
        if !token.is_empty()
            && let Err(e) = Core::get(cx).secrets.set(VOICE_TOKEN_NAME, &token)
        {
            return self.say_voice(format!("Not saved: {e}."), true, cx);
        }
        // The token is in the keychain now and should be nowhere else.
        self.voice_token
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.voice_token_saved = true;
        cx.emit(SettingsEvent::Voice(Some(url)));
        self.say_voice("Saved. The token is in the keychain.", false, cx);
    }

    fn remove_voice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = Core::get(cx).secrets.delete(VOICE_TOKEN_NAME) {
            return self.say_voice(format!("Not removed: {e}."), true, cx);
        }
        self.voice_token_saved = false;
        self.movers = None;
        self.voice_url
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.emit(SettingsEvent::Voice(None));
        self.say_voice(
            "Removed. The token is deleted from the keychain.",
            false,
            cx,
        );
    }

    fn choose_movers(&mut self, movers: u8, cx: &mut Context<Self>) {
        self.movers = Some(movers);
        cx.emit(SettingsEvent::Movers(movers));
        cx.notify();
    }

    fn voice_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let saved_url = Core::get(cx).voice_url.as_ref().map(|u| u.to_string());
        let saved = self.voice_token_saved && saved_url.is_some();
        let body: AnyElement = if saved {
            let movers = self.movers.unwrap_or(3);
            let choice = |n: u8, id: &'static str, label: &'static str| {
                let button = Button::new(id)
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_movers(n, cx)));
                if movers == n {
                    button.primary()
                } else {
                    button
                }
            };
            v_flex()
                .gap_3()
                .child(
                    h_flex()
                        .gap_3()
                        .px_3()
                        .py(px(10.))
                        .border_1()
                        .border_color(Palette::line())
                        .rounded(px(8.))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.))
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .gap_2()
                                        .child("Set \u{b7}")
                                        .child(div().font_family(MONO).child(saved_url.unwrap_or_default())),
                                )
                                .child(ui::label("Token saved in the keychain.")),
                        )
                        .child(
                            Button::new("remove-voice")
                                .small()
                                .label("Remove")
                                .on_click(cx.listener(|this, _, window, cx| this.remove_voice(window, cx))),
                        ),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .child(
                            v_flex()
                                .flex_1()
                                // Without this the text keeps its width and
                                // pushes the choice out of the panel.
                                .min_w_0()
                                .child("Movers in a market update")
                                .child(ui::label("The biggest moves over 24 hours, of at least 1%. Applies from the next update.")),
                        )
                        .child(div().flex_shrink_0().child(choice(3, "movers-3", "Three")))
                        .child(div().flex_shrink_0().child(choice(5, "movers-5", "Five"))),
                )
                .into_any_element()
        } else {
            v_flex()
                .gap(px(4.))
                .child(ui::label("Address"))
                .child(Input::new(&self.voice_url))
                .child(ui::label("Token"))
                .child(
                    h_flex()
                        .gap_3()
                        .child(div().flex_1().child(Input::new(&self.voice_token)))
                        .child(Button::new("save-voice").primary().label("Save").on_click(
                            cx.listener(|this, _, window, cx| this.save_voice(window, cx)),
                        )),
                )
                .into_any_element()
        };
        ui::panel()
            .px_5()
            .py_4()
            .gap_3()
            .child(ui::heading("VOICE SERVICE"))
            .child(ui::label(VOICE_NOTE))
            .child(body)
            .children(self.voice_message.clone().map(|(text, problem)| {
                div()
                    .id("voice-message")
                    .text_size(px(12.5))
                    .text_color(if problem {
                        Palette::amber_text()
                    } else {
                        Palette::muted()
                    })
                    .child(text)
                    .test_support()
            }))
            .into_any_element()
    }

    /// galata-markets is connected: an address is saved and its token is in
    /// the keychain.
    fn saved(&self, cx: &gpui_kit::App) -> bool {
        self.token_saved && Core::get(cx).markets_url.is_some()
    }

    fn say(&mut self, text: impl Into<SharedString>, problem: bool, cx: &mut Context<Self>) {
        self.message = Some((text.into(), problem));
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = match Address::parse(&self.url.read(cx).value()) {
            Ok(url) => url,
            Err(e) => return self.say(format!("Not saved: {e}"), true, cx),
        };
        let token = self.token.read(cx).value().trim().to_string();
        if token.is_empty() && !self.token_saved {
            return self.say("Not saved: enter galata-markets' token.", true, cx);
        }
        if !token.is_empty()
            && let Err(e) = Core::get(cx).secrets.set(MARKETS_TOKEN_NAME, &token)
        {
            return self.say(format!("Not saved: {e}."), true, cx);
        }
        // The token is in the keychain now and should be nowhere else.
        self.token
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.token_saved = true;
        cx.emit(SettingsEvent::Markets(Some(url)));
        self.say("Saved. The token is in the keychain.", false, cx);
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = Core::get(cx).secrets.delete(MARKETS_TOKEN_NAME) {
            return self.say(format!("Not removed: {e}."), true, cx);
        }
        self.token_saved = false;
        self.url
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.emit(SettingsEvent::Markets(None));
        self.say(
            "Removed. The token is deleted from the keychain.",
            false,
            cx,
        );
    }

    fn markets_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let saved = self.saved(cx);
        let body: AnyElement = if saved {
            let saved_url = Core::get(cx).markets_url.as_ref().map(|u| u.to_string());
            h_flex()
                .gap_3()
                .px_3()
                .py(px(10.))
                .border_1()
                .border_color(Palette::line())
                .rounded(px(8.))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.))
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .child("Connected \u{b7}")
                                .child(
                                    div().font_family(MONO).child(saved_url.unwrap_or_default()),
                                ),
                        )
                        .child(ui::label("Token saved in the keychain.")),
                )
                .child(
                    Button::new("remove-markets")
                        .small()
                        .label("Remove")
                        .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx))),
                )
                .into_any_element()
        } else {
            v_flex()
                .gap(px(4.))
                .child(ui::label("Address"))
                .child(Input::new(&self.url))
                .child(ui::label("Token"))
                .child(
                    h_flex()
                        .gap_3()
                        .child(div().flex_1().child(Input::new(&self.token)))
                        .child(
                            Button::new("save-markets")
                                .primary()
                                .label("Save")
                                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                        ),
                )
                .into_any_element()
        };
        ui::panel()
            .px_5()
            .py_4()
            .gap_3()
            .child(ui::heading("GALATA-MARKETS"))
            .child(ui::label(MARKETS_NOTE))
            .child(body)
            .children(self.message.clone().map(|(text, problem)| {
                div()
                    .id("markets-message")
                    .text_size(px(12.5))
                    .text_color(if problem {
                        Palette::amber_text()
                    } else {
                        Palette::muted()
                    })
                    .child(text)
                    .test_support()
            }))
            .into_any_element()
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("settings-page")
            .size_full()
            .overflow_y_scroll()
            .child(
                h_flex().w_full().justify_center().p_5().child(
                    v_flex()
                        .w(px(680.))
                        .max_w_full()
                        .flex_shrink_0()
                        .gap_4()
                        .child(
                            h_flex()
                                .child(
                                    div()
                                        .text_size(px(20.))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .child("Settings"),
                                )
                                .child(div().flex_1())
                                .child(
                                    Button::new("settings-done").small().label("Done").on_click(
                                        cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Done)),
                                    ),
                                ),
                        )
                        .child(self.markets_panel(cx))
                        .child(self.voice_panel(cx)),
                ),
            )
            .test_support()
    }
}

#[cfg(test)]
impl Settings {
    pub fn set_text(&self, url: &str, token: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.url
            .update(cx, |input, cx| input.set_value(url.to_string(), window, cx));
        self.token.update(cx, |input, cx| {
            input.set_value(token.to_string(), window, cx)
        });
    }

    pub fn click_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(window, cx);
    }

    pub fn click_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remove(window, cx);
    }

    pub fn message(&self) -> Option<String> {
        self.message.as_ref().map(|(t, _)| t.to_string())
    }

    pub fn set_voice_text(
        &self,
        url: &str,
        token: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.voice_url
            .update(cx, |input, cx| input.set_value(url.to_string(), window, cx));
        self.voice_token.update(cx, |input, cx| {
            input.set_value(token.to_string(), window, cx)
        });
    }

    pub fn click_save_voice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_voice(window, cx);
    }

    pub fn voice_message(&self) -> Option<String> {
        self.voice_message.as_ref().map(|(t, _)| t.to_string())
    }

    pub fn token_field(&self, cx: &gpui_kit::App) -> String {
        self.token.read(cx).value().to_string()
    }
}
