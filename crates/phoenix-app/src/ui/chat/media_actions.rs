use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString};

use crate::app::PhoenixApp;
use crate::backend::AttachmentPatch;
use crate::model::{Attachment, AttachmentKind, Id, Message};

pub use phoenix_chat_ui::media_actions::{MediaActionsHost, Owner, edit_patch, remove_patch, set_owner};

pub fn bar(a: &Attachment, group: SharedString, width: f32, visual: bool, single: bool) -> Option<AnyElement> {
    phoenix_chat_ui::media_actions::bar::<PhoenixApp>(a, group, width, visual, single)
}

impl MediaActionsHost for PhoenixApp {
    fn open_attachment_edit(o: Owner, a: Attachment) {
        open_edit(o, a);
    }

    fn open_attachment_remove(o: Owner, id: Id) {
        open_remove(o, id);
    }

    fn replace_with(&mut self, m: Message, cx: &mut Context<Self>) {
        self.replace_message(m, cx);
    }

    fn set_chat_error(&mut self, e: SharedString) {
        self.chat.error = Some(e);
    }
}

impl PhoenixApp {
    pub(crate) fn patch_attachments(&mut self, channel: Id, message: Id, list: Vec<AttachmentPatch>, cx: &mut Context<Self>) {
        phoenix_chat_ui::media_actions::patch_attachments(self, channel, message, list, cx);
    }
}

fn open_edit(o: Owner, a: Attachment) {
    use crate::ui::modals::{Field, Form, Modal};
    let visual = matches!(a.kind, AttachmentKind::Image | AttachmentKind::Video);
    let mut fields = vec![Field::new(crate::t!("upload.filename"), "".into(), a.filename.to_string()).disabled()];
    if visual {
        fields.push(Field::new(crate::t!("upload.description"), crate::t!("upload.description_ph"), a.description.as_deref().unwrap_or_default().to_owned()).rows(3).max_len(1024));
    }
    let preview = (a.kind == AttachmentKind::Image).then(|| {
        let src = crate::media::resized(&a.url, a.width.min(1024), a.height.min(1024));
        (gpui::ImageSource::from(src), a.width, a.height)
    });
    crate::actions::open_modal(
        Modal::Form(Form {
            title: crate::t!("upload.modify"),
            subtitle: None,
            fields,
            choices: Vec::new(),
            choice: None,
            check: Some((crate::t!("upload.mark_spoiler"), a.spoiler)),
            submit: crate::t!("upload.save"),
            danger: false,
            preview,
            width: 480.,
            on_submit: Rc::new(move |app: &mut PhoenixApp, v: Vec<String>, _: Option<usize>, cx: &mut gpui::Context<PhoenixApp>| {
                let mut v = v.into_iter().skip(1);
                let description = if visual { v.next().unwrap_or_default() } else { a.description.as_deref().unwrap_or_default().to_owned() };
                let spoiler = v.next().is_some_and(|s| s == "1");
                app.patch_attachments(o.channel, o.message, edit_patch(&o.attachments, a.id, description.trim(), spoiler), cx);
            }),
        }),
        None,
    );
}

fn open_remove(o: Owner, id: Id) {
    use crate::ui::modals::{Form, Modal};
    crate::actions::open_modal(
        Modal::Form(Form {
            title: crate::t!("media_actions.remove_title"),
            subtitle: Some(crate::t!("media_actions.remove_body")),
            fields: Vec::new(),
            choices: Vec::new(),
            choice: None,
            check: None,
            submit: crate::t!("media_actions.remove_confirm"),
            danger: true,
            preview: None,
            width: 440.,
            on_submit: Rc::new(move |app: &mut PhoenixApp, _: Vec<String>, _: Option<usize>, cx: &mut gpui::Context<PhoenixApp>| app.patch_attachments(o.channel, o.message, remove_patch(&o.attachments, id), cx)),
        }),
        None,
    );
}
