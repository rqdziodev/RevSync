use super::*;
use config::Profile;
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

impl View {
    pub(super) fn profile_buttons(cx: &Context<Self>) -> Div {
        row()
            .child(label("KALIBRACJA I RPM"))
            .child(Self::button(cx, "Wczytaj .txt", false, |v| {
                v.profile_dialog(false)
            }))
            .child(Self::button(cx, "Zapisz .txt", false, |v| {
                v.profile_dialog(true)
            }))
    }
    fn profile_dialog(&mut self, export: bool) {
        if let Err(e) = self.transfer_profile(export) {
            MessageDialog::new()
                .set_title("RevSync · Profil licznika")
                .set_level(MessageLevel::Error)
                .set_description(format!("{e:#}"))
                .show();
        }
    }
    fn transfer_profile(&mut self, export: bool) -> anyhow::Result<()> {
        let picker = FileDialog::new().add_filter("Profil RevSync", &["txt"]);
        if export {
            let text = Profile::export(&self.engine.settings.lock())?;
            if let Some(path) = picker
                .set_title("Zapisz kalibrację i RPM")
                .set_file_name("RevSync-RPM.txt")
                .save_file()
            {
                anyhow::ensure!(
                    path.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("txt")),
                    "Zapisz profil z rozszerzeniem .txt."
                );
                std::fs::write(path, text)?;
            }
            return Ok(());
        }
        let Some(path) = picker.set_title("Wczytaj kalibrację i RPM").pick_file() else {
            return Ok(());
        };
        let profile = Profile::read(std::fs::File::open(path)?)?;
        let sound = self.engine.settings.lock().audio.clone();
        let sample_info = sound.as_ref().map_or_else(
            || "Nie wybrano nagrania.".to_string(),
            |name| format!("RPM próbki zostanie ustawione dla „{name}”."),
        );
        if MessageDialog::new().set_title("RevSync · Wczytać profil?")
            .set_description(format!("{}\n\nZastąpić bieżącą kalibrację i ustawienia RPM? {sample_info} Wybrany dźwięk i źródło obrazu pozostaną bez zmian.",profile.summary()))
            .set_buttons(MessageButtons::YesNo).show()!=MessageDialogResult::Yes {
            return Ok(());
        }
        let needs_source = {
            let mut s = self.engine.settings.lock();
            anyhow::ensure!(
                s.audio == sound,
                "Zmieniono aktywny dźwięk. Wczytaj profil ponownie."
            );
            profile.apply(&mut s);
            s.tab = 1;
            s.source.is_empty()
        };
        self.corner = None;
        self.hover = None;
        self.sample = None;
        self.frozen = false;
        self.pressed = false;
        self.waiting = true;
        self.tool = 0;
        self.engine.stats.lock().preview = None;
        self.choose = needs_source;
        if needs_source {
            self.sources = engine_core::sources();
        }
        Ok(())
    }
}
