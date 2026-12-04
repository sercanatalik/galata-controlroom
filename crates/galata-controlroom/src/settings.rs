//! Settings: where galata-markets answers, and its token.
//!
//! The address is remembered in the app's settings file. The token is kept
//! in the macOS Keychain, never in a file, and is not shown again after
//! saving.

use galata_controlroom_core::address::Address;
use galata_controlroom_core::secrets::MARKETS_TOKEN_NAME;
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

pub enum SettingsEvent {
    /// Read galata-markets at this address from now on, or nowhere.
    Markets(Option<Address>),
    Done,
}

pub struct Settings {
    url: Entity<InputState>,
    token: Entity<InputState>,
    token_saved: bool,
    message: Option<(SharedString, bool)>,
}

impl EventEmitter<SettingsEvent> for Settings {}

impl Settings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let core = Core::get(cx);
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
        Self {
            url,
            token,
            token_saved,
            message: None,
        }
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
                        .child(self.markets_panel(cx)),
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

    pub fn token_field(&self, cx: &gpui_kit::App) -> String {
        self.token.read(cx).value().to_string()
    }
}
