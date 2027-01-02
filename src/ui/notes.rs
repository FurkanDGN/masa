use crate::beyin::Saved;
use crate::texts::to_user;
use gpui_kit::{
    component::{
        ActiveTheme as _, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        text::{TextView, TextViewState},
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};
use std::path::PathBuf;

pub enum NotesEvent {
    Chat(String),
    File(PathBuf),
    Close,
}

pub struct NotesPage {
    folder: PathBuf,
    notes: Option<Vec<Saved>>,
    wanted: Option<String>,
    open: Option<(usize, Entity<TextViewState>)>,
}

impl EventEmitter<NotesEvent> for NotesPage {}

impl NotesPage {
    pub fn new(folder: PathBuf, wanted: Option<String>) -> Self {
        Self {
            folder,
            notes: None,
            wanted,
            open: None,
        }
    }

    pub fn fill(&mut self, notes: Vec<Saved>, cx: &mut Context<Self>) {
        let wanted = self.wanted.take();
        let wanted = wanted.and_then(|id| notes.iter().position(|note| note.event_id == id));
        self.notes = Some(notes);
        if let Some(ix) = wanted {
            self.toggle(ix, cx);
        }
        cx.notify();
    }

    pub fn notes(&self) -> &[Saved] {
        self.notes.as_deref().unwrap_or_default()
    }

    pub fn opened(&self) -> Option<&Saved> {
        self.notes().get(self.open.as_ref()?.0)
    }

    fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.open = match &self.open {
            Some((open, _)) if *open == ix => None,
            _ => self.notes().get(ix).map(|note| {
                // Markdown joins lines that have no blank line between them.
                let text = note.text.replacen(":\n", ":\n\n", 1);
                (ix, cx.new(|cx| TextViewState::markdown(&text, cx)))
            }),
        };
        cx.notify();
    }

    fn note(&self, ix: usize, note: &Saved, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let open = self.open.as_ref().filter(|(open, _)| *open == ix);
        let ago = to_user::ago(crate::model::now_millis().saturating_sub(note.at));
        let file = note.path.clone();
        v_flex()
            .when(ix > 0, |this| {
                this.border_t_1().border_color(cx.theme().border)
            })
            .child(
                h_flex()
                    .id(("note", ix))
                    .role(Role::Button)
                    .aria_label(note.title.clone())
                    .h(px(48.))
                    .px_4()
                    .gap_3()
                    .cursor_pointer()
                    .hover(|this| this.bg(cx.theme().foreground.opacity(0.04)))
                    .child(
                        Icon::new(match open {
                            Some(_) => IconName::ChevronDown,
                            None => IconName::ChevronRight,
                        })
                        .small(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(note.title.clone()),
                    )
                    .child(div().flex_shrink_0().text_sm().text_color(muted).child(ago))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(ix, cx))),
            )
            .children(open.map(|(_, text)| {
                v_flex()
                    .px_4()
                    .pb_4()
                    .gap_3()
                    .child(
                        TextView::new(text)
                            .selectable(true)
                            .on_link_click(|link, _, _, cx| cx.open_url(link)),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .children(note.job.clone().map(|job| {
                                Button::new("to-chat")
                                    .small()
                                    .label(to_user::GO_TO_CHAT)
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(NotesEvent::Chat(job.clone()))
                                    }))
                            }))
                            .child(
                                Button::new("to-file")
                                    .small()
                                    .ghost()
                                    .label(to_user::OPEN_FILE)
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(NotesEvent::File(file.clone()))
                                    })),
                            ),
                    )
            }))
    }
}

impl Render for NotesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let column = || v_flex().w_full().max_w(px(760.)).mx_auto().px_6();
        let folder = self.folder.clone();
        let notes = self.notes().iter().enumerate();
        let notes: Vec<_> = notes
            .map(|(ix, note)| self.note(ix, note, cx).into_any_element())
            .collect();
        let empty = match &self.notes {
            None => Some(to_user::READING_FILES),
            Some(notes) => notes.is_empty().then_some(to_user::NO_SAVED_NOTES),
        };
        v_flex()
            .size_full()
            .child(
                column().pt_6().pb_4().child(
                    h_flex()
                        .gap_2()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_xl().child(to_user::NOTES))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(muted)
                                        .truncate()
                                        .child(self.folder.display().to_string()),
                                ),
                        )
                        .child(
                            Button::new("open-notes-folder")
                                .ghost()
                                .label(to_user::OPEN_FOLDER)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(NotesEvent::File(folder.clone()))
                                })),
                        )
                        .child(
                            Button::new("close")
                                .label(to_user::DONE)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(NotesEvent::Close))),
                        ),
                ),
            )
            .child(
                div()
                    .id("notes-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(column().pt_2().pb_6().map(|this| {
                        match empty {
                            Some(empty) => this.child(div().text_color(muted).child(empty)),
                            None => this.child(
                                v_flex()
                                    .rounded(cx.theme().radius * 1.5)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .children(notes),
                            ),
                        }
                    })),
            )
    }
}
