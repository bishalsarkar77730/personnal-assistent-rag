use std::sync::atomic::Ordering;

use anyhow::{Context, Result, ensure};

use super::{Assistant, Inner};
use crate::bundles;
use crate::voice::input::Control;
use crate::voice::owner::known;

impl Inner {
    pub(super) fn owner_ready(&self) -> Result<()> {
        ensure!(bundles::OWNER.installed(&self.paths.models()), "Download the voice check files first.");
        ensure!(known(&self.paths.voiceprint(), bundles::OWNER_ID), "Teach Nova your voice first.");
        Ok(())
    }
}

impl Assistant {
    pub fn voice_teach(&self) -> Result<()> {
        let i = &self.inner;
        ensure!(bundles::OWNER.installed(&i.paths.models()), "Download the voice check files first.");
        ensure!(i.settings.read().voice_input, "Turn on listening first, so Nova can hear you.");
        ensure!(!i.gaming.load(Ordering::SeqCst), "Nova is not listening while a game is full screen. Try again after the game.");
        ensure!(i.system.lock().microphone.is_some(), "No microphone is ready yet.");
        i.voice.send(Control::Teach(true));
        Ok(())
    }

    pub fn voice_teach_cancel(&self) {
        self.inner.voice.send(Control::Teach(false));
    }

    pub fn voice_forget(&self) -> Result<()> {
        self.voice_check_off()?;
        match std::fs::remove_file(self.inner.paths.voiceprint()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).context("Your voice could not be forgotten"),
            _ => {}
        }
        self.inner.apply_voice();
        Ok(())
    }

    pub(super) fn voice_check_off(&self) -> Result<()> {
        let mut settings = self.settings();
        if !settings.only_my_voice {
            return Ok(());
        }
        settings.only_my_voice = false;
        self.save_settings(settings)
    }
}
