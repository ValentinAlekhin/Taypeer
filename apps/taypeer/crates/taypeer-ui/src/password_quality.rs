//! Bounded background assessment and native presentation of entered password quality.
use crate::style::tr;
use gpui_kit::{
    component::{input::InputState, *},
    prelude::FluentBuilder,
    *,
};
use taypeer_core::password_quality::{
    MAX_ASSESSED_CHARACTERS, PasswordAssessment, PasswordQuality as Quality, assess_password,
};
use zeroize::Zeroizing;

/// One running assessment and one replaceable latest prefix; no raw estimator result is retained.
#[derive(Default)]
pub struct PasswordQuality {
    revision: u64,
    latest: Option<Zeroizing<String>>,
    running: Option<Task<()>>,
    assessment: Option<PasswordAssessment>,
}
impl PasswordQuality {
    /// Queue the current input without materializing its unrestricted contents.
    pub fn request(&mut self, input: &Entity<InputState>, cx: &mut Context<Self>) {
        self.revision += 1;
        self.assessment = None;
        // One extra character conveys partial=true; the actual command still uses the full input.
        let prefix = input
            .read(cx)
            .text()
            .chars()
            .take(MAX_ASSESSED_CHARACTERS + 1)
            .collect::<String>();
        self.latest = (!prefix.is_empty()).then(|| Zeroizing::new(prefix));
        self.start(cx);
        cx.notify();
    }
    fn start(&mut self, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let Some(prefix) = self.latest.take() else {
            return;
        };
        let revision = self.revision;
        let task = cx
            .background_executor()
            .spawn(async move { assess_password(&prefix) });
        self.running = Some(cx.spawn(async move |this, cx| {
            let assessment = task.await;
            let _ = this.update(cx, |this, cx| {
                this.running = None;
                if this.revision == revision {
                    this.assessment = assessment;
                }
                this.start(cx);
                cx.notify();
            });
        }));
    }
    /// Invalidate late results and erase the queued prefix when the owning form leaves or freezes.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        self.latest = None;
        self.assessment = None;
        // Keep a running bounded job until it finishes; a new input cannot spawn a second one.
        cx.notify();
    }
}
impl Render for PasswordQuality {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(assessment) = self.assessment else {
            return div().into_any_element();
        };
        let (label, color) = match assessment.quality {
            Quality::Low => ("ui.quality_low", cx.theme().danger),
            Quality::Medium => ("ui.quality_medium", cx.theme().warning),
            Quality::High => ("ui.quality_high", cx.theme().success),
        };
        v_flex()
            .gap_1()
            .child(
                div()
                    .id("password-quality")
                    .test_support()
                    .aria_label(tr(label))
                    .text_color(color)
                    .child(tr(label)),
            )
            .when(assessment.partial, |body| {
                body.child(
                    div()
                        .id("password-quality-partial")
                        .test_support()
                        .aria_label(tr("ui.password_quality_partial"))
                        .text_color(cx.theme().muted_foreground)
                        .child(tr("ui.password_quality_partial")),
                )
            })
            .into_any_element()
    }
}
