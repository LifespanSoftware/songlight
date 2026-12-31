//! The error report on About. People always see it before they send it.
use super::*;
use songlight::report::{self, Phase, SITE};

#[derive(Default)]
pub struct Draft {
    doing: String,
    reply: String,
}

impl App {
    pub(super) fn report_part(&mut self, ui: &mut Ui, cfg: &Config) {
        ui.add_space(32.0);
        heading(ui, "Errors", "SongLight keeps a list of what goes wrong on this PC. It's only sent if you send it.");
        let phase = lock(&self.shared.report).clone();
        let n = report::count();
        let Some(mut d) = self.report.take() else {
            ui.label(match n {
                0 => "No errors".to_string(),
                1 => "1 error in the list".to_string(),
                n => format!("{n} errors in the list"),
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Report a problem").on_hover_text("Shows what would be sent first").clicked() {
                    *lock(&self.shared.report) = Phase::Idle;
                    self.report = Some(Draft::default());
                }
                if ui.add_enabled(n > 0, Button::new("Clear the list")).clicked() {
                    report::clear();
                }
            });
            if let Phase::Sent(r) = &phase {
                let r = if r.is_empty() { String::new() } else { format!(" Your reference is {r}.") };
                ui.label(format!("Sent. Thank you, this helps us fix it.{r}"));
            }
            return;
        };
        let busy = phase == Phase::Sending;
        let field = |text, hint| TextEdit::singleline(text).background_color(CONTROL).hint_text(hint).desired_width(480.0).margin(Margin::symmetric(8, 8));
        ui.add_enabled(!busy, field(&mut d.doing, "What were you doing? (optional)").char_limit(1000));
        ui.add_enabled(!busy, field(&mut d.reply, "Your email address, if you'd like a reply (optional)").char_limit(200));
        ui.add_space(8.0);
        ui.label(RichText::new("This is what will be sent. Names, passwords and addresses have been taken out, but it may name a music file.").color(MUTED));
        let text = report::text(cfg, &d.doing, &d.reply);
        Frame::new().fill(PANEL).corner_radius(6).inner_margin(12).show(ui, |ui| {
            ScrollArea::vertical().id_salt("report").min_scrolled_height(180.0).max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.add(Label::new(RichText::new(&text).monospace().size(13.0)).wrap().selectable(true));
            });
        });
        ui.add_space(8.0);
        let mut open = true;
        ui.horizontal(|ui| {
            let b = Button::new(RichText::new(if busy { "Sending" } else { "Send to Lifespan Software" }).color(ROOM)).fill(TEXT).min_size(vec2(200.0, 34.0));
            if ui.add_enabled(!busy, b).clicked() {
                report::send(&self.shared, text.clone());
            }
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(text.clone());
            }
            if ui.add_enabled(!busy, Button::new("Cancel")).clicked() {
                open = false;
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("We only use it to find and fix problems.").color(MUTED));
            ui.hyperlink_to("Privacy policy", format!("{SITE}/privacy"));
        });
        if let Phase::Failed(e) = &phase {
            ui.label(RichText::new(e).color(WARN));
        }
        if open && !matches!(phase, Phase::Sent(_)) {
            self.report = Some(d);
        }
    }
}
