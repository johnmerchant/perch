//! The picture in a review item's notification: the tracked object's
//! snapshot, cut to the shape of Plasma's preview strip.

use crate::{client_object::cache_dir, frigate, native, session};
use cxx_qt_lib::{QImage, QRect, TransformationMode};
use serde_json::Value;

/// Plasma's preview strip, width by height: a popup 18 grid units (324)
/// wide and an "enormous" icon (128) high, less the small spacing (4) around
/// the picture. A picture of this shape leaves no bars beside it.
const STRIP: f64 = 324.0 / 128.0;
/// The buttons cover the strip's right, from here on, and its top.
const BUTTONS_LEFT: f64 = 0.55;
/// Where the middle of the object goes, from the left.
const OBJECT_AT: f64 = 0.33;
/// The least of the frame's width to show, so that a small object keeps its
/// surroundings and its sharpness.
const LEAST_WIDTH: f64 = 0.5;
/// Room around the object, as a share of its size.
const ROOM: f64 = 0.08;
/// Enough for the popup on a 2x screen.
const WIDEST: i32 = 648;

/// A part of a picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What to show of a `width` by `height` frame with an object at `at`
/// ([x, y, width, height], as shares of the frame): all of the object, left
/// of the buttons where there is room, else as low as it goes. An object too
/// tall for the strip keeps its height. None without a sensible object.
pub fn cut(width: f64, height: f64, at: [f64; 4]) -> Option<Cut> {
    let [x, y, w, h] = at;
    if !(width >= 1.0 && height >= 1.0 && at.iter().all(|v| v.is_finite()) && w > 0.0 && h > 0.0) {
        return None;
    }
    let left = ((x - w * ROOM) * width).clamp(0.0, width);
    let right = ((x + w * (1.0 + ROOM)) * width).clamp(0.0, width);
    let top = ((y - h * ROOM) * height).clamp(0.0, height);
    let bottom = ((y + h * (1.0 + ROOM)) * height).clamp(0.0, height);
    if right - left < 1.0 || bottom - top < 1.0 {
        return None;
    }
    let cut_width = (width * LEAST_WIDTH)
        .max((right - left) / BUTTONS_LEFT)
        .max((bottom - top) * STRIP)
        .min(width)
        .min((height * STRIP).max(right - left));
    let cut_height = (cut_width / STRIP).max(bottom - top).min(height);

    let cut_x = (f64::midpoint(left, right) - cut_width * OBJECT_AT)
        .min(left)
        .max(right - cut_width)
        .min(width - cut_width)
        .max(0.0);
    let under_buttons = right - cut_x > cut_width * BUTTONS_LEFT;
    let cut_y = if under_buttons {
        bottom - cut_height
    } else {
        f64::midpoint(top, bottom) - cut_height / 2.0
    };
    Some(Cut {
        x: cut_x,
        y: cut_y.min(height - cut_height).max(0.0),
        width: cut_width,
        height: cut_height,
    })
}

/// The first tracked object of a review item: its id.
fn object_id(review: &Value) -> Option<&str> {
    review["data"]["detections"].as_array()?.first()?.as_str()
}

/// Its box in the snapshot, as shares of the frame.
fn object_box(event: &Value) -> Option<[f64; 4]> {
    let b = event["data"]["box"].as_array()?;
    let mut at = [0.0; 4];
    if b.len() != at.len() {
        return None;
    }
    for (to, from) in at.iter_mut().zip(b) {
        *to = from.as_f64()?;
    }
    Some(at)
}

/// The picture for a review item's notification, saved in the cache: its
/// file:// URL. None when Frigate has no snapshot of the object (yet).
pub fn picture(review: &Value) -> Option<String> {
    let review_id = review["id"].as_str()?;
    let event = format!("/api/events/{}", frigate::encode(object_id(review)?));
    let session = session::current()?;
    let get = |path: &str, limit: u64| {
        let mut r = session.send("GET", path, None, &[]).ok()?;
        if !r.status().is_success() {
            return None;
        }
        r.body_mut().with_config().limit(limit).read_to_vec().ok()
    };
    let bytes = get(&format!("{event}/snapshot.jpg?height=720&bbox=0"), 16 << 20)?;
    let at = object_box(&serde_json::from_slice(&get(&event, 1 << 20)?).ok()?)?;

    let image = QImage::from_data(&bytes, None)?;
    let part = cut(f64::from(image.width()), f64::from(image.height()), at)?;
    #[allow(clippy::cast_possible_truncation)] // Inside the image.
    let [x, y, width, height] = [part.x, part.y, part.width, part.height].map(|v| v.round() as i32);
    let mut image = image.copy(&QRect::new(x, y, width, height));
    if width > WIDEST {
        image = image.scaled_to_width(WIDEST, TransformationMode::SmoothTransformation);
    }
    let name: String = review_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .collect();
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(format!("notification-{name}.jpg"));
    let file = file.to_str()?;
    native::save_image(&image, file, 80).then(|| format!("file://{file}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const W: f64 = 1280.0;
    const H: f64 = 720.0;

    /// The cut, checked to be in the frame and to hold the object.
    fn checked(at: [f64; 4]) -> Cut {
        let c = cut(W, H, at).unwrap();
        let near = 1e-6;
        assert!(c.x >= 0.0 && c.y >= 0.0, "{c:?}");
        assert!(
            c.x + c.width <= W + near && c.y + c.height <= H + near,
            "{c:?}"
        );
        assert!(
            c.x <= at[0] * W + near && c.x + c.width >= (at[0] + at[2]).min(1.0) * W - near,
            "{c:?}"
        );
        assert!(
            c.y <= at[1] * H + near && c.y + c.height >= (at[1] + at[3]).min(1.0) * H - near,
            "{c:?}"
        );
        c
    }

    fn fills_strip(c: Cut) -> bool {
        (c.width / c.height - STRIP).abs() < 0.01
    }

    #[test]
    fn objects_everywhere_are_kept_whole_and_fill_the_strip() {
        for at in [
            [0.45, 0.4, 0.1, 0.2],
            [0.0, 0.4, 0.1, 0.2],
            [0.9, 0.4, 0.1, 0.2],
            [0.45, 0.0, 0.1, 0.2],
            [0.45, 0.8, 0.1, 0.2],
            [0.9, 0.0, 0.1, 0.2],
            [0.2, 0.3, 0.7, 0.5],
        ] {
            assert!(fills_strip(checked(at)), "{at:?}");
        }
    }

    #[test]
    fn an_object_is_left_of_the_buttons_when_there_is_room() {
        let at = [0.45, 0.4, 0.1, 0.2];
        let c = checked(at);
        assert!(((at[0] + at[2]) * W - c.x) / c.width < BUTTONS_LEFT);
    }

    #[test]
    fn an_object_at_the_right_edge_sits_low() {
        let at = [0.9, 0.4, 0.1, 0.2];
        let c = checked(at);
        let below = c.y + c.height - (at[1] + at[3]) * H;
        assert!(below < at[3] * H * 0.1, "{c:?}");
    }

    #[test]
    fn a_tall_object_keeps_its_height() {
        let c = checked([0.4, 0.02, 0.2, 0.96]);
        assert!(!fills_strip(c));
        assert!((c.width - W).abs() < 1e-6 && (c.height - H).abs() < 1e-6);
    }

    #[test]
    fn a_frame_wider_than_the_strip() {
        let c = cut(3840.0, 1080.0, [0.6, 0.1, 0.1, 0.8]).unwrap();
        assert!(fills_strip(c) && c.height <= 1080.0);
        let c = cut(3840.0, 1080.0, [0.0, 0.1, 1.0, 0.8]).unwrap();
        assert!((c.width - 3840.0).abs() < 1e-6);
    }

    #[test]
    fn nonsense_has_no_cut() {
        for at in [
            [0.1, 0.1, 0.0, 0.1],
            [f64::NAN, 0.0, 0.1, 0.1],
            [2.0, 2.0, 0.1, 0.1],
            [-1.0, 0.0, 0.1, 0.1],
        ] {
            assert_eq!(cut(W, H, at), None);
        }
        assert_eq!(cut(0.0, 0.0, [0.1, 0.1, 0.1, 0.1]), None);
    }

    #[test]
    fn the_object_of_a_review_item() {
        let review = json!({"data": {"detections": ["1.2-abc", "3.4-def"]}});
        assert_eq!(object_id(&review), Some("1.2-abc"));
        assert_eq!(object_id(&json!({"data": {"detections": []}})), None);
        let event = json!({"data": {"box": [0.1, 0.2, 0.3, 0.4]}});
        assert_eq!(object_box(&event), Some([0.1, 0.2, 0.3, 0.4]));
        assert_eq!(object_box(&json!({"data": {"box": null}})), None);
        assert_eq!(object_box(&json!({"data": {"box": [1, 2]}})), None);
    }
}
