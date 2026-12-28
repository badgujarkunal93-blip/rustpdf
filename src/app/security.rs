use super::*;

impl RustPdfApp {
    pub(super) fn ui_protect(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Protect,
            "Protect PDF",
            "Encrypt a PDF with AES-256 and granular access permissions.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui_kit::password_input(
                        ui,
                        "User password",
                        &mut this.sec_user_pw,
                        &mut this.sec_show_pw,
                        "Required to open PDF",
                        None,
                    );
                    ui.add_space(SP_8);
                    let mismatch = !this.sec_user_pw.is_empty()
                        && !this.sec_user_pw_confirm.is_empty()
                        && this.sec_user_pw != this.sec_user_pw_confirm;
                    ui_kit::password_input(
                        ui,
                        "Confirm user password",
                        &mut this.sec_user_pw_confirm,
                        &mut this.sec_show_pw,
                        "Repeat user password",
                        if mismatch {
                            Some("Passwords do not match.")
                        } else {
                            None
                        },
                    );
                    ui.add_space(SP_8);
                    ui_kit::password_input(
                        ui,
                        "Owner password (optional)",
                        &mut this.sec_owner_pw,
                        &mut this.sec_show_pw,
                        "Required to change permissions",
                        None,
                    );
                    ui.add_space(SP_12);
                    ui.label(theme::type_body_strong("Permissions", t));
                    ui.add_space(SP_4);
                    ui.checkbox(&mut this.sec_allow_print, "Allow printing");
                    ui.checkbox(&mut this.sec_allow_copy, "Allow copying text & images");
                    ui.checkbox(&mut this.sec_allow_edit, "Allow editing & annotations");
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some()
                        && !mismatch
                        && (!this.sec_user_pw.is_empty() || !this.sec_owner_pw.is_empty());
                    if ui_kit::primary_button(ui, "Encrypt (AES-256) & Save", can_go, true)
                        .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::Protect) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveProtect, "protected.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_unlock(&mut self, ui: &mut egui::Ui) {
        ui_kit::tool_header(
            ui,
            IconKind::Unlock,
            "Unlock PDF",
            "Remove password protection from an encrypted PDF.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui_kit::password_input(
                        ui,
                        "PDF Password",
                        &mut this.sec_unlock_pw,
                        &mut this.sec_show_pw,
                        "Enter current password",
                        None,
                    );
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Unlock & Save", this.single_pdf.is_some(), true)
                        .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::Unlock) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveUnlock, "unlocked.pdf");
                        }
                    }
                });
            },
        );
    }
}
