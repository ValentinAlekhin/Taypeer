//! Bundled product icons with the kit assets as fallback.

use gpui_kit::assets::Assets;
use gpui_kit::{AssetSource, SharedString};

/// Embedded product icons; no network asset fetches.
pub struct ProductAssets;
impl AssetSource for ProductAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if let Some(name) = path
            .strip_prefix("ui-icons/")
            .and_then(|p| p.strip_suffix(".svg"))
        {
            return ui_icon(name);
        }
        Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        Assets.list(path)
    }
}

#[derive(serde::Deserialize)]
struct ExtraIcon {
    name: String,
    paths: Vec<ExtraPath>,
}
#[derive(serde::Deserialize)]
struct ExtraPath {
    data: String,
}

fn ui_icon(name: &str) -> gpui_kit::Result<Option<std::borrow::Cow<'static, [u8]>>> {
    use std::{borrow::Cow, collections::BTreeMap, sync::LazyLock};
    static EXTRAS: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
        let icons: Vec<ExtraIcon> = serde_json::from_str(include_str!(
            "../../../../../wireframes/assets/lucide-extra.json"
        ))
        .expect("validated embedded Lucide paths");
        icons.into_iter().map(|icon| {
            let paths = icon.paths.iter().map(|path| format!("<path d=\"{}\"/>", path.data)).collect::<String>();
            (icon.name.trim_start_matches("Icon / lucide:").to_owned(), format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{paths}</svg>"))
        }).collect()
    });
    // Action icons belong to presentation, independently of the entry-icon domain.
    let local = match name {
        "download" => Some(include_str!("../../../../../resources/lucide/download.svg")),
        "fingerprint" => Some(include_str!(
            "../../../../../resources/lucide/fingerprint.svg"
        )),
        "lock-keyhole" => Some(include_str!(
            "../../../../../resources/lucide/lock-keyhole.svg"
        )),
        "trash" | "trash-2" => Some(include_str!("../../../../../resources/lucide/trash-2.svg")),
        "refresh-cw" => Some(include_str!(
            "../../../../../resources/lucide/refresh-cw.svg"
        )),
        "lock" => Some(include_str!("../../../../../resources/lucide/lock.svg")),
        _ => None,
    };
    let bytes = if let Some(svg) = EXTRAS.get(name) {
        Some(Cow::Borrowed(svg.as_bytes()))
    } else if let Some(svg) = local {
        Some(Cow::Borrowed(svg.as_bytes()))
    } else if name == "x" {
        Some(Cow::Borrowed(br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="m18 6-12 12M6 6l12 12"/></svg>"#.as_slice()))
    } else {
        match taypeer_core::LucideKey::try_from(name.to_owned()) {
            Ok(key) => Some(Cow::Borrowed(key.svg().as_bytes())),
            Err(_) => Assets.load(&format!("icons/{name}.svg"))?,
        }
    };
    // A 2.1-unit stroke in the 24-unit viewBox renders at the mockups' 1.4 px at 16 px.
    Ok(bytes.map(|bytes| {
        Cow::Owned(
            String::from_utf8_lossy(&bytes)
                .replace("stroke-width=\"2\"", "stroke-width=\"2.1\"")
                .into_bytes(),
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_use_design_stroke() {
        for name in [
            "key-round",
            "dice-5",
            "image",
            "link",
            "download",
            "fingerprint",
            "lock-keyhole",
            "trash",
            "trash-2",
            "refresh-cw",
            "lock",
            "x",
        ] {
            let svg = ProductAssets
                .load(&format!("ui-icons/{name}.svg"))
                .expect("embedded product icon")
                .expect("visible product icon");
            let svg = std::str::from_utf8(&svg).expect("SVG text");
            assert!(svg.contains("<svg"), "{name}");
            assert!(svg.contains("viewBox=\"0 0 24 24\""), "{name}");
            assert!(svg.contains("stroke=\"currentColor\""), "{name}");
            assert!(svg.contains("stroke-width=\"2.1\""), "{name}");
        }
        // The kit fallback also contains fill-only icons; do not invent a stroke.
        assert_eq!(
            ProductAssets.load("ui-icons/github.svg").expect("fallback"),
            Assets.load("icons/github.svg").expect("kit icon")
        );
    }
}
