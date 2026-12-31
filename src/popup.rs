use crate::{client_object::cache_dir, frigate, native, session};
use cxx_qt_lib::{QImage, QRect, TransformationMode};
use serde_json::Value;

const PLASMA_GRID_UNIT: f64 = 18.0;
const PLASMA_POPUP_WIDTH: f64 = 18.0 * PLASMA_GRID_UNIT;
const PLASMA_ENORMOUS_ICON: f64 = 128.0;
const PREVIEW_STRIP_ASPECT: f64 = PLASMA_POPUP_WIDTH / PLASMA_ENORMOUS_ICON;
const BUTTONS_START_AT_SHARE: f64 = 0.55;
const OBJECT_MIDDLE_AT_SHARE: f64 = 0.33;
const LEAST_SHARE_OF_FRAME_WIDTH: f64 = 0.5;
const ROOM_AS_SHARE_OF_OBJECT: f64 = 0.08;
const POPUP_WIDTH_ON_2X_SCREEN: i32 = 648;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutInPixels {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn cut(width: f64, height: f64, object_in_shares: [f64; 4]) -> Option<CutInPixels> {
    let [x, y, w, h] = object_in_shares;
    if !(width >= 1.0
        && height >= 1.0
        && object_in_shares.iter().all(|v| v.is_finite())
        && w > 0.0
        && h > 0.0)
    {
        return None;
    }
    let left = ((x - w * ROOM_AS_SHARE_OF_OBJECT) * width).clamp(0.0, width);
    let right = ((x + w * (1.0 + ROOM_AS_SHARE_OF_OBJECT)) * width).clamp(0.0, width);
    let top = ((y - h * ROOM_AS_SHARE_OF_OBJECT) * height).clamp(0.0, height);
    let bottom = ((y + h * (1.0 + ROOM_AS_SHARE_OF_OBJECT)) * height).clamp(0.0, height);
    if right - left < 1.0 || bottom - top < 1.0 {
        return None;
    }
    let cut_width = (width * LEAST_SHARE_OF_FRAME_WIDTH)
        .max((right - left) / BUTTONS_START_AT_SHARE)
        .max((bottom - top) * PREVIEW_STRIP_ASPECT)
        .min(width)
        .min((height * PREVIEW_STRIP_ASPECT).max(right - left));
    let cut_height = (cut_width / PREVIEW_STRIP_ASPECT)
        .max(bottom - top)
        .min(height);

    let cut_x = (f64::midpoint(left, right) - cut_width * OBJECT_MIDDLE_AT_SHARE)
        .min(left)
        .max(right - cut_width)
        .min(width - cut_width)
        .max(0.0);
    let under_buttons = right - cut_x > cut_width * BUTTONS_START_AT_SHARE;
    let cut_y = if under_buttons {
        bottom - cut_height
    } else {
        f64::midpoint(top, bottom) - cut_height / 2.0
    };
    Some(CutInPixels {
        x: cut_x,
        y: cut_y.min(height - cut_height).max(0.0),
        width: cut_width,
        height: cut_height,
    })
}

fn first_object_id(review: &Value) -> Option<&str> {
    review["data"]["detections"].as_array()?.first()?.as_str()
}

fn object_box_in_shares(event: &Value) -> Option<[f64; 4]> {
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

pub fn picture(review: &Value) -> Option<String> {
    let review_id = review["id"].as_str()?;
    let event = format!("/api/events/{}", frigate::encode(first_object_id(review)?));
    let session = session::current()?;
    let get = |path: &str, limit: u64| {
        let mut r = session.send("GET", path, None, &[]).ok()?;
        if !r.status().is_success() {
            return None;
        }
        r.body_mut().with_config().limit(limit).read_to_vec().ok()
    };
    let bytes = get(&format!("{event}/snapshot.jpg?height=720&bbox=0"), 16 << 20)?;
    let at = object_box_in_shares(&serde_json::from_slice(&get(&event, 1 << 20)?).ok()?)?;

    let image = QImage::from_data(&bytes, None)?;
    let part = cut(f64::from(image.width()), f64::from(image.height()), at)?;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the cut is inside the image"
    )]
    let [x, y, width, height] = [part.x, part.y, part.width, part.height].map(|v| v.round() as i32);
    let mut image = image.copy(&QRect::new(x, y, width, height));
    if width > POPUP_WIDTH_ON_2X_SCREEN {
        image = image.scaled_to_width(
            POPUP_WIDTH_ON_2X_SCREEN,
            TransformationMode::SmoothTransformation,
        );
    }
    let name: String = review_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .collect();
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("notification-{name}.jpg"));
    let file = path.to_str()?;
    native::save_image(&image, file, 80).then(|| crate::urls::file_url(&path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const W: f64 = 1280.0;
    const H: f64 = 720.0;

    fn cut_in_frame_holding_object(at: [f64; 4]) -> CutInPixels {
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

    fn fills_strip(c: CutInPixels) -> bool {
        (c.width / c.height - PREVIEW_STRIP_ASPECT).abs() < 0.01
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
            assert!(fills_strip(cut_in_frame_holding_object(at)), "{at:?}");
        }
    }

    #[test]
    fn an_object_is_left_of_the_buttons_when_there_is_room() {
        let at = [0.45, 0.4, 0.1, 0.2];
        let c = cut_in_frame_holding_object(at);
        assert!(((at[0] + at[2]) * W - c.x) / c.width < BUTTONS_START_AT_SHARE);
    }

    #[test]
    fn an_object_at_the_right_edge_sits_low() {
        let at = [0.9, 0.4, 0.1, 0.2];
        let c = cut_in_frame_holding_object(at);
        let below = c.y + c.height - (at[1] + at[3]) * H;
        assert!(below < at[3] * H * 0.1, "{c:?}");
    }

    #[test]
    fn a_tall_object_keeps_its_height() {
        let c = cut_in_frame_holding_object([0.4, 0.02, 0.2, 0.96]);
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
        assert_eq!(first_object_id(&review), Some("1.2-abc"));
        assert_eq!(first_object_id(&json!({"data": {"detections": []}})), None);
        let event = json!({"data": {"box": [0.1, 0.2, 0.3, 0.4]}});
        assert_eq!(object_box_in_shares(&event), Some([0.1, 0.2, 0.3, 0.4]));
        assert_eq!(object_box_in_shares(&json!({"data": {"box": null}})), None);
        assert_eq!(
            object_box_in_shares(&json!({"data": {"box": [1, 2]}})),
            None
        );
    }
}
