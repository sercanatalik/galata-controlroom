//! The window: the title bar with the sections, the section shown, and the
//! footer; settings over it while they are open.

use galata_controlroom_core::address::Address;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::tab::TabBar;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Subscription, TestSupportExt, Window, div, px};

use crate::Core;
use crate::algos::Algos;
use crate::settings::{Settings, SettingsEvent};
use crate::theme::{MONO, Palette};

/// The token's client at galata-markets: the one galata-desk uses.
pub const CLIENT: &str = "controlboard";

/// What the room shows. One section for now; the next ones take their place
/// beside it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Algos,
}

impl Section {
    pub fn name(self) -> &'static str {
        match self {
            Section::Algos => "Algos",
        }
    }
}

pub struct Room {
    section: Section,
    algos: Entity<Algos>,
    /// The settings page, while it is open over the section. The section
    /// underneath is kept, so closing settings returns to it as it was.
    settings: Option<(Entity<Settings>, Subscription)>,
}

impl Room {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let algos = cx.new(|cx| Algos::new(window, cx));
        #[allow(unused_mut)]
        let mut this = Self {
            section: Section::Algos,
            algos,
            settings: None,
        };
        #[cfg(feature = "shot")]
        if std::env::var("GALATA_CONTROLROOM_SHOT_STATE")
            .unwrap_or_default()
            .split(',')
            .any(|kv| kv == "settings=1")
        {
            this.open_settings(window, cx);
        }
        this
    }

    /// Show the settings page over the section.
    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            return;
        }
        let view = cx.new(|cx| Settings::new(window, cx));
        let events = cx.subscribe_in(&view, window, |this, _, event, _, cx| match event {
            SettingsEvent::Markets(url) => this.set_markets(url.clone(), cx),
            SettingsEvent::Done => this.close_settings(cx),
        });
        self.settings = Some((view, events));
        cx.notify();
    }

    pub fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings = None;
        cx.notify();
    }

    /// Read galata-markets at this address from now on, or nowhere, and
    /// remember it.
    fn set_markets(&mut self, url: Option<Address>, cx: &mut Context<Self>) {
        let core = cx.global_mut::<Core>();
        core.markets_url = url.clone();
        let settings = galata_controlroom_core::store::Settings { markets_url: url };
        // Not remembered is not a reason to stop: it is asked again next launch.
        let _ = core.store.save_settings(&settings);
        self.algos.update(cx, |view, cx| view.reconnect(cx));
        cx.notify();
    }
}

impl Render for Room {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = h_flex()
            .gap_2()
            // The family's mark: the Galata Tower.
            .child(
                gpui_kit::svg()
                    .path(crate::theme::LOGO)
                    .size(px(18.))
                    .flex_shrink_0()
                    .text_color(Palette::text()),
            )
            .child(
                div()
                    .text_color(Palette::amber())
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("galata"),
            )
            .child(div().text_color(Palette::muted()).child("controlroom"));
        let settings_button = Button::new("settings")
            .small()
            .ghost()
            .icon(Icon::new(IconName::Settings))
            .tooltip("Settings")
            .on_click(cx.listener(|this, _, window, cx| {
                if this.settings.is_some() {
                    this.close_settings(cx);
                } else {
                    this.open_settings(window, cx);
                }
            }));
        let sections = [Section::Algos];
        let chosen = sections
            .iter()
            .position(|s| *s == self.section)
            .unwrap_or(0);
        let switch = TabBar::new("sections")
            .segmented()
            .small()
            .selected_index(chosen)
            .on_click(cx.listener(move |this, ix: &usize, _, cx| {
                this.section = sections.get(*ix).copied().unwrap_or(Section::Algos);
                cx.notify();
            }))
            .children(sections.iter().map(|s| s.name()).collect::<Vec<_>>());
        let status = self.algos.read(cx).status();
        let last_read = self.algos.read(cx).last_read();
        let (switch, body) = match &self.settings {
            Some((settings, _)) => (None, settings.clone().into_any_element()),
            None => (Some(switch), self.algos.clone().into_any_element()),
        };
        let footer = h_flex()
            .id("footer")
            .h(px(30.))
            .px_4()
            .gap_4()
            .border_t_1()
            .border_color(Palette::line())
            .text_size(px(12.))
            .text_color(Palette::muted())
            .child(div().font_family(MONO).child(last_read))
            .child(div().flex_1())
            .child(
                h_flex().gap_2().child("client").child(
                    div()
                        .font_family(MONO)
                        .text_color(Palette::text())
                        .child(CLIENT),
                ),
            )
            .test_support();

        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new()
                    .child(h_flex().gap_4().child(title).children(switch))
                    .child(div().flex_1())
                    .child(status)
                    .child(settings_button),
            )
            .child(div().flex_1().min_h_0().child(body))
            .child(footer)
    }
}

#[cfg(test)]
impl Room {
    pub fn settings_view(&self) -> Option<Entity<Settings>> {
        self.settings.as_ref().map(|(view, _)| view.clone())
    }

    pub fn algos_view(&self) -> Entity<Algos> {
        self.algos.clone()
    }
}
