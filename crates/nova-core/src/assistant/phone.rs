use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Weak};

use anyhow::Result;
use serde_json::{Value, json};

use super::actions::screenshot_text;
use super::{Asked, Assistant, Inner};
use crate::events::{Event, Source, Speaker};
use crate::files;
use crate::link::{Did, Host, Link, Order, PhonesView, Quick};
use crate::system::{self, MediaKey};

const SHOWN_MESSAGES: usize = 60;

pub(super) fn link(data: &Path, host: Weak<dyn Host>) -> Link {
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    #[cfg(feature = "test-endpoint")]
    if std::env::var_os("NOVA_TEST_LOOPBACK").is_some() {
        let here = std::net::Ipv4Addr::LOCALHOST;
        return Link::tuned(data, VERSION, host, crate::link::Tuning { interface: here, firewall: false, ..Default::default() });
    }
    Link::new(data, VERSION, host)
}

impl Host for Inner {
    fn greeting(&self) -> Value {
        let messages = self.messages.lock();
        json!({
            "messages": messages[messages.len().saturating_sub(SHOWN_MESSAGES)..],
            "state": *self.state.lock(),
            "confirm": self.open_question(),
            "control": self.control.lock().clone(),
            "system": self.system.lock().clone(),
            "settings": { "voice_gender": self.settings.read().voice_gender, "screen_view": self.settings.read().screen_view },
        })
    }

    fn order<'a>(&'a self, order: Order) -> Pin<Box<dyn Future<Output = Did> + Send + 'a>> {
        Box::pin(async move {
            let Some(this) = self.me.upgrade() else { return Did::failed("Nova is closing") };
            let result = match order {
                Order::Say(text) => {
                    Self::take_turn(&this, text, Asked::Phone).await;
                    Ok(None)
                }
                Order::Answer(yes) => {
                    Self::take_turn(&this, if yes { "haan" } else { "nahi" }.into(), Asked::Phone).await;
                    Ok(None)
                }
                Order::Stop => {
                    this.cancel();
                    Ok(None)
                }
                Order::Rest(time) => {
                    this.rest(time);
                    Ok(None)
                }
                Order::OpenFile(path) => match this.known_file(&path) {
                    Ok(path) => this.blocking(move |_| files::open(&path)).await.map(|()| None),
                    Err(e) => Err(e),
                },
                Order::Do(quick) => this.quick(quick).await,
            };
            match result {
                Ok(value) => Did { value, error: None },
                Err(e) => Did::failed(format!("{e:#}")),
            }
        })
    }

    fn changed(&self, view: PhonesView) {
        self.emit(Event::Phones { phones: view });
    }

    fn may_view(&self) -> bool {
        self.settings.read().screen_view
    }

    fn viewed(&self, phone: &str, on: bool) {
        tracing::info!(on, "a phone is viewing the screen");
        let mut viewers = self.viewers.lock();
        if on {
            viewers.push(phone.to_owned());
        } else if let Some(at) = viewers.iter().position(|v| v == phone) {
            viewers.remove(at);
        }
        self.emit(Event::Watched { phone: viewers.last().cloned() });
    }
}

impl Inner {
    async fn quick(self: &Arc<Self>, quick: Quick) -> Result<Option<u8>> {
        if quick == Quick::Screenshot {
            let path = self.blocking(|_| system::screenshot()).await?;
            let hit = files::describe(&path)?;
            let text = screenshot_text(&hit);
            self.push(Speaker::Assistant, text, Some(Source::Device), vec![hit], false);
            return Ok(None);
        }
        self.blocking(move |_| {
            Ok(match quick {
                Quick::VolumeUp => Some(system::step_volume(true)?),
                Quick::VolumeDown => {
                    system::step_volume(false)?;
                    Some(system::audible_volume()?)
                }
                Quick::Mute => {
                    system::toggle_mute()?;
                    Some(system::audible_volume()?)
                }
                Quick::BrightnessUp => Some(system::step_brightness(true)?),
                Quick::BrightnessDown => Some(system::step_brightness(false)?),
                Quick::PlayPause => nothing(system::media(MediaKey::PlayPause))?,
                Quick::Next => nothing(system::media(MediaKey::Next))?,
                Quick::Previous => nothing(system::media(MediaKey::Previous))?,
                Quick::Lock => nothing(system::lock())?,
                Quick::ShowDesktop => nothing(system::show_desktop())?,
                Quick::Screenshot => None,
            })
        })
        .await
    }
}

fn nothing(done: Result<()>) -> Result<Option<u8>> {
    done.map(|()| None)
}

impl Assistant {
    pub fn phone_add(&self) {
        self.inner.link.add_phone();
    }

    pub fn phone_add_cancel(&self) {
        self.inner.link.cancel_add();
    }

    pub fn phone_answer(&self, yes: bool) {
        self.inner.link.answer(yes);
    }

    pub fn watched_by(&self) -> Option<String> {
        self.inner.viewers.lock().last().cloned()
    }

    pub fn stop_viewing(&self) {
        self.inner.link.stop_viewing();
    }

    pub fn phone_remove(&self, id: &str) -> Result<()> {
        self.inner.link.remove(id)
    }
}
