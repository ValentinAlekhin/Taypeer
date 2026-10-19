//! Safe acquisition feedback; a staged icon is distinct from saving its object.
use gpui_kit::{
    component::{
        WindowExt,
        notification::{Notification, NotificationType},
    },
    *,
};
use taypeer_ui::{FormError, style::tr};

struct ImageFeedback;

pub(super) fn show(result: Result<(), FormError>, window: &mut Window, cx: &mut App) {
    if matches!(
        result,
        Err(FormError::Canceled | FormError::Runtime(taypeer_runtime::RuntimeError::Closed))
    ) {
        return;
    }
    let (kind, key, id) = match result {
        Ok(()) => (
            NotificationType::Success,
            "ui.image_loaded",
            "image-load-success",
        ),
        Err(error) => (NotificationType::Error, error.key(), "image-load-error"),
    };
    window.push_notification(
        Notification::new()
            .id::<ImageFeedback>()
            .with_type(kind)
            // Keep feedback clear of the inspector toolbar and modal primary actions.
            .placement(Anchor::BottomLeft)
            .content(move |_, _, _| {
                div()
                    .id(id)
                    .test_support()
                    .aria_label(tr(key))
                    .child(tr(key))
                    .into_any_element()
            }),
        cx,
    );
}
