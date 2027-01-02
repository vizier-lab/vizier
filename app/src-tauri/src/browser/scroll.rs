//! What of a page can be scrolled, and whether a scroll moved anything. An agent reads the
//! whole loaded page at once, so without this nothing tells it that a list grows further down.

use serde_json::{Value, json};

use super::{input::Place, page::Tab, tools::Fail};

const PROBE: &str = include_str!("scroll.js");

fn probe(what: &str, at: Option<(f64, f64)>) -> String {
    let (x, y) = at.unwrap_or_default();
    format!("({PROBE})({},{x},{y})", json!(what))
}

/// `{ y, height, view, more_below, area? }` of the page; `area` is the largest part of it that
/// scrolls by itself, with the point to scroll it `at`.
pub async fn view(tab: &Tab) -> Result<Value, Fail> {
    tab.probe(&probe("view", None)).await
}

/// Remember where everything that a wheel at this point could scroll is now.
pub async fn before(tab: &Tab, x: f64, y: f64) -> Result<(), Fail> {
    tab.probe(&probe("before", Some((x, y)))).await.map(|_| ())
}

/// `{ moved, y, height, view, more_below }` of the part that scrolled since [`before`]. `None`
/// when it cannot be known: another document, or a frame of another site.
pub async fn after(tab: &Tab) -> Option<Value> {
    tab.probe(&probe("after", None)).await.ok().filter(|v| v.is_object())
}

/// Where a wheel without a target goes: the middle of the window, or of the part that scrolls
/// when the page itself does not.
pub fn default_point(view: &Value, w: f64, h: f64) -> (f64, f64) {
    let page_scrolls = view["height"].as_f64() > view["view"].as_f64();
    let at = &view["area"]["at"];
    match (at["x"].as_f64(), at["y"].as_f64()) {
        (Some(x), Some(y)) if !page_scrolls => (x, y),
        _ => (w / 2.0, h / 2.0),
    }
}

/// The middle of what shows of `place` in a window of `w` by `h`: the middle of a long element
/// may be off screen, where a wheel reaches nothing.
pub fn visible_centre(place: &Place, w: f64, h: f64) -> (f64, f64) {
    let middle = |start: f64, size: f64, limit: f64| {
        let last = (limit - 1.0).max(0.0);
        (start.clamp(0.0, last) + (start + size).clamp(0.0, last)) / 2.0
    };
    (middle(place.x, place.w, w), middle(place.y, place.h, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_goes_to_what_shows_of_a_long_element() {
        let long = Place { x: 100.0, y: -500.0, w: 200.0, h: 5000.0 };
        assert_eq!(visible_centre(&long, 1000.0, 601.0), (200.0, 300.0));
        let small = Place { x: 10.0, y: 20.0, w: 20.0, h: 20.0 };
        assert_eq!(visible_centre(&small, 1000.0, 600.0), (20.0, 30.0));
    }

    #[test]
    fn a_wheel_without_a_target_goes_to_the_part_that_scrolls() {
        let area = json!({ "at": { "x": 150, "y": 400 } });
        let still = json!({ "height": 800, "view": 800, "area": area });
        assert_eq!(default_point(&still, 1000.0, 800.0), (150.0, 400.0));
        let scrolls = json!({ "height": 3000, "view": 800, "area": area });
        assert_eq!(default_point(&scrolls, 1000.0, 800.0), (500.0, 400.0));
        assert_eq!(default_point(&Value::Null, 1000.0, 800.0), (500.0, 400.0));
    }
}
