//! The agent's hands: clicks, typing, keys and scrolling sent as the browser's own input, which
//! a page cannot tell from a person's. Password fields are refused here, before anything is
//! sent, although the protocol itself would allow them.
//!
//! An action answers `{ target, name, changed }` as the page script did: where it happened, for
//! the card's marker, and whether a field's value changed.

use serde_json::{Value, json};

use super::{
    cancel::Cancel,
    outline::{Target, index_dom},
    page::Tab,
    scroll,
    tools::{Fail, Go, PersonInput, Press},
};

/// A box in the page's viewport, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Place {
    fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn json(&self) -> Value {
        json!({ "x": self.x.round(), "y": self.y.round(), "w": self.w.round(), "h": self.h.round() })
    }
}

/// A quad's bounding box.
fn place_of(quad: &[Value]) -> Option<Place> {
    let xs: Vec<f64> = quad.iter().step_by(2).filter_map(Value::as_f64).collect();
    let ys: Vec<f64> = quad.iter().skip(1).step_by(2).filter_map(Value::as_f64).collect();
    if xs.len() != 4 || ys.len() != 4 {
        return None;
    }
    let (x0, x1) = (xs.iter().copied().fold(f64::MAX, f64::min), xs.iter().copied().fold(f64::MIN, f64::max));
    let (y0, y1) = (ys.iter().copied().fold(f64::MAX, f64::min), ys.iter().copied().fold(f64::MIN, f64::max));
    Some(Place {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

fn gone() -> Fail {
    Fail::new("stale_ref", "that element is gone; read the page again")
}

/// Where `target` is on screen now, scrolled into view first. An element of an out-of-process
/// frame is measured in its frame, then moved by where the frame sits on the page.
pub async fn locate(tab: &Tab, target: &Target) -> Result<Place, Fail> {
    let session = target.session.as_deref();
    let node = json!({ "backendNodeId": target.backend });
    tab.cdp
        .call("DOM.scrollIntoViewIfNeeded", node.clone(), session)
        .await
        .map_err(|_| gone())?;
    let quads = tab.cdp.call("DOM.getContentQuads", node, session).await.map_err(|_| gone())?;
    let mut place = quads["quads"]
        .as_array()
        .and_then(|q| q.first())
        .and_then(Value::as_array)
        .and_then(|q| place_of(q))
        .ok_or_else(|| Fail::new("no_element", "that element is not on screen"))?;
    if let Some(session) = session {
        let (dx, dy) = frame_offset(tab, session).await?;
        place.x += dx;
        place.y += dy;
    }
    Ok(place)
}

/// Where an out-of-process frame's content starts on the page.
async fn frame_offset(tab: &Tab, session: &str) -> Result<(f64, f64), Fail> {
    let Some((_, frame_id, _)) = tab.frames().into_iter().find(|(s, _, _)| s == session) else {
        return Err(Fail::new("stale_ref", "that frame is gone; read the page again"));
    };
    let owner = tab.cdp.call("DOM.getFrameOwner", json!({ "frameId": frame_id }), None).await?;
    let model = tab
        .cdp
        .call("DOM.getBoxModel", json!({ "backendNodeId": owner["backendNodeId"] }), None)
        .await?;
    let content = model["model"]["content"].as_array().cloned().unwrap_or_default();
    let place = place_of(&content).ok_or_else(|| Fail::new("no_element", "that frame is not on screen"))?;
    Ok((place.x, place.y))
}

/// The element at a point of the visible page.
async fn at_point(tab: &Tab, x: f64, y: f64) -> Result<Target, Fail> {
    let nowhere = || Fail::new("no_element", format!("nothing is at {x},{y}"));
    let found = tab
        .cdp
        .call(
            "DOM.getNodeForLocation",
            json!({ "x": x.round() as i64, "y": y.round() as i64, "ignorePointerEventsNone": true }),
            None,
        )
        .await
        .map_err(|_| nowhere())?;
    let backend = found["backendNodeId"].as_i64().ok_or_else(nowhere)?;
    describe(tab, json!({ "backendNodeId": backend }), None).await
}

/// A [`Target`] for a node, by `backendNodeId` or `objectId`.
async fn describe(tab: &Tab, node: Value, session: Option<&str>) -> Result<Target, Fail> {
    let described = tab.cdp.call("DOM.describeNode", node, session).await.map_err(|_| gone())?;
    let node = &described["node"];
    let backend = node["backendNodeId"].as_i64().ok_or_else(gone)?;
    let info = index_dom(node).remove(&backend).unwrap_or_default();
    Ok(Target {
        session: session.map(str::to_string),
        backend,
        role: String::new(),
        password: info.is_password(),
        tag: info.tag,
    })
}

/// The element's accessible name, as the outline shows it.
async fn name_of(tab: &Tab, target: &Target) -> String {
    let tree = tab
        .cdp
        .call(
            "Accessibility.getPartialAXTree",
            json!({ "backendNodeId": target.backend, "fetchRelatives": false }),
            target.session.as_deref(),
        )
        .await;
    let name = tree.ok().and_then(|t| t["nodes"][0]["name"]["value"].as_str().map(str::to_string));
    super::outline::clip(&name.unwrap_or_default(), 100)
}

/// Call `function` on the element with `this` bound to it. Returns the result's value, or the
/// handle of an element it returns. A string `code: message` it returns is the action's failure.
async fn on_element(tab: &Tab, target: &Target, function: &str, args: &[Value], by_value: bool) -> Result<Value, Fail> {
    let object = tab.resolve(target).await?;
    let arguments: Vec<Value> = args.iter().map(|value| json!({ "value": value })).collect();
    let answer = tab
        .cdp
        .call(
            "Runtime.callFunctionOn",
            json!({ "objectId": object, "functionDeclaration": function, "arguments": arguments, "returnByValue": by_value }),
            target.session.as_deref(),
        )
        .await?;
    if answer.get("exceptionDetails").is_some() {
        return Err(Fail::new("unsupported", "the page refused the action"));
    }
    let result = &answer["result"];
    if let Some(text) = result["value"].as_str()
        && let Some(fail) = refusal(text)
    {
        return Err(fail);
    }
    Ok(if by_value { result["value"].clone() } else { result.clone() })
}

fn refusal(text: &str) -> Option<Fail> {
    let (code, message) = text.split_once(": ")?;
    ["no_element", "refused"].contains(&code).then(|| Fail::new(code, message))
}

const DISABLED: &str = "function(){return !!this.disabled}";

/// The field `type` goes into: the element, the control of a label, or a field inside it.
const FIELD: &str = "function(){const low=s=>(''+(s||'')).toLowerCase();\
const text=e=>{const g=low(e.tagName);if(g==='textarea')return true;if(g!=='input')return false;\
return ' checkbox radio button submit reset file image range color '.indexOf(' '+low(e.type)+' ')<0};\
const t=this;let f=null;if(text(t)||t.isContentEditable)f=t;else if(low(t.tagName)==='label'&&t.control)f=t.control;\
else if(t.querySelector)f=t.querySelector('input,textarea,[contenteditable=\"\"],[contenteditable=\"true\"]');\
if(!f)return 'no_element: that element does not take text';\
if(f.disabled||f.readOnly)return 'no_element: that field cannot be edited';return f}";

/// A field's text, with the caret put where typing goes: everything selected, or at the end.
const PREPARE: &str = "function(append){const v=this.isContentEditable?''+this.textContent:''+this.value;this.focus();\
if(this.isContentEditable){const r=document.createRange();r.selectNodeContents(this);if(append)r.collapse(false);\
const s=getSelection();s.removeAllRanges();s.addRange(r)}else{try{if(append)this.setSelectionRange(v.length,v.length);\
else this.select()}catch(e){if(!append&&this.select)this.select()}}return v}";

const VALUE: &str = "function(){return this.isContentEditable?''+this.textContent:''+this.value}";

/// Choose an option by label or value, set the way frameworks that track a field notice.
const CHOOSE: &str = "function(wanted){if((this.tagName||'').toLowerCase()!=='select')return 'no_element: that element is not a list of options';\
const low=s=>(''+(s||'')).replace(/\\s+/g,' ').trim().toLowerCase();const want=low(wanted);const before=this.value;const labels=[];\
for(const o of this.options){if(low(o.text)===want||low(o.value)===want){\
const set=Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set;set.call(this,o.value);\
this.dispatchEvent(new Event('input',{bubbles:true,composed:true}));this.dispatchEvent(new Event('change',{bubbles:true}));\
return before!==this.value}labels.push(low(o.text).slice(0,40))}\
return 'no_element: no option \"'+wanted+'\"; the options are '+labels.slice(0,20).join(', ')}";

async fn mouse(tab: &Tab, kind: &str, x: f64, y: f64, extra: Value) -> Result<(), Fail> {
    let mut params = json!({ "type": kind, "x": x, "y": y });
    if let (Some(params), Some(extra)) = (params.as_object_mut(), extra.as_object()) {
        params.extend(extra.clone());
    }
    tab.cdp.call("Input.dispatchMouseEvent", params, None).await.map(|_| ())
}

async fn click_at(tab: &Tab, x: f64, y: f64, cancel: &Cancel) -> Result<(), Fail> {
    mouse(tab, "mouseMoved", x, y, json!({})).await?;
    cancel.check()?;
    mouse(tab, "mousePressed", x, y, json!({ "button": "left", "buttons": 1, "clickCount": 1 })).await?;
    mouse(tab, "mouseReleased", x, y, json!({ "button": "left", "buttons": 0, "clickCount": 1 })).await
}

pub fn refuse_password(target: &Target) -> Result<(), Fail> {
    if target.password {
        return Err(Fail::new("refused", "password fields are typed by the person; use browser_ask_person"));
    }
    Ok(())
}

/// A key, as the browser's input wants it.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub key: String,
    pub code: String,
    pub vk: i64,
    pub text: Option<String>,
    /// Alt 1, Control 2, Meta 4, Shift 8.
    pub modifiers: i64,
}

impl Key {
    pub fn named(name: &str) -> Self {
        let named = |key: &str, vk: i64, text: Option<&str>| Self {
            key: key.into(),
            code: if key == " " { "Space".into() } else { key.into() },
            vk,
            text: text.map(str::to_string),
            modifiers: 0,
        };
        match name {
            "Enter" => named("Enter", 13, Some("\r")),
            "Tab" => named("Tab", 9, None),
            "Escape" | "Esc" => named("Escape", 27, None),
            "Backspace" => named("Backspace", 8, None),
            "Delete" => named("Delete", 46, None),
            "ArrowUp" => named("ArrowUp", 38, None),
            "ArrowDown" => named("ArrowDown", 40, None),
            "ArrowLeft" => named("ArrowLeft", 37, None),
            "ArrowRight" => named("ArrowRight", 39, None),
            "Home" => named("Home", 36, None),
            "End" => named("End", 35, None),
            "PageUp" => named("PageUp", 33, None),
            "PageDown" => named("PageDown", 34, None),
            "Space" | " " => named(" ", 32, Some(" ")),
            other => {
                let mut chars = other.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => {
                        let upper = c.to_ascii_uppercase();
                        let (code, vk) = if c.is_ascii_alphabetic() {
                            (format!("Key{upper}"), i64::from(upper as u8))
                        } else if c.is_ascii_digit() {
                            (format!("Digit{c}"), i64::from(c as u8))
                        } else {
                            (String::new(), 0)
                        };
                        Self {
                            key: c.to_string(),
                            code,
                            vk,
                            text: Some(c.to_string()),
                            modifiers: 0,
                        }
                    }
                    _ => named(other, 0, None),
                }
            }
        }
    }

    /// `Control+Shift+Tab` and the like.
    pub fn combo(combo: &str) -> Self {
        let parts: Vec<&str> = combo.split('+').collect();
        let (last, held) = match parts.split_last() {
            Some((last, held)) if !last.is_empty() => (*last, held),
            _ => ("+", &[][..]),
        };
        let mut key = Self::named(last);
        for part in held {
            key.modifiers |= match part.to_ascii_lowercase().as_str() {
                "alt" | "option" => 1,
                "control" | "ctrl" => 2,
                "meta" | "cmd" | "command" => 4,
                "shift" => 8,
                _ => 0,
            };
        }
        // Held keys other than Shift make no text.
        if key.modifiers & !8 != 0 {
            key.text = None;
        }
        key
    }

    /// The editing command of a shortcut. A synthesized key does not reach the platform's own
    /// shortcut handling, so `Control+a` would otherwise select nothing on macOS.
    fn command(&self) -> Option<&'static str> {
        if self.modifiers & (2 | 4) == 0 {
            return None;
        }
        match self.key.to_ascii_lowercase().as_str() {
            "a" => Some("selectAll"),
            "c" => Some("copy"),
            "x" => Some("cut"),
            "v" => Some("paste"),
            "z" if self.modifiers & 8 != 0 => Some("redo"),
            "z" => Some("undo"),
            _ => None,
        }
    }
}

pub async fn press(tab: &Tab, key: &Key) -> Result<(), Fail> {
    key_event(tab, key, true).await?;
    key_event(tab, key, false).await
}

/// One half of a key press.
async fn key_event(tab: &Tab, key: &Key, pressed: bool) -> Result<(), Fail> {
    if !pressed {
        let up = json!({ "type": "keyUp", "key": key.key, "code": key.code, "windowsVirtualKeyCode": key.vk, "modifiers": key.modifiers });
        return tab.cdp.call("Input.dispatchKeyEvent", up, None).await.map(|_| ());
    }
    let mut down = json!({
        "type": if key.text.is_some() { "keyDown" } else { "rawKeyDown" },
        "key": key.key,
        "code": key.code,
        "windowsVirtualKeyCode": key.vk,
        "modifiers": key.modifiers,
    });
    if let Some(text) = &key.text {
        down["text"] = json!(text);
        down["unmodifiedText"] = json!(text);
    }
    if let Some(command) = key.command() {
        down["commands"] = json!([command]);
    }
    tab.cdp.call("Input.dispatchKeyEvent", down, None).await.map(|_| ())
}

/// Replay what the person did on the card. Unlike the agent's actions, nothing is refused: the
/// person may type a password.
pub async fn replay(tab: &Tab, input: &PersonInput) -> Result<(), Fail> {
    match input {
        PersonInput::Mouse {
            action,
            x,
            y,
            button,
            buttons,
            click_count,
            modifiers,
        } => {
            let kind = match action {
                Press::Down => "mousePressed",
                Press::Up => "mouseReleased",
                Press::Move => "mouseMoved",
            };
            let button = if ["left", "middle", "right"].contains(&button.as_str()) { button.as_str() } else { "none" };
            let extra = json!({ "button": button, "buttons": buttons, "clickCount": click_count, "modifiers": modifiers });
            mouse(tab, kind, *x, *y, extra).await
        }
        PersonInput::Wheel { x, y, dx, dy, modifiers } => {
            mouse(tab, "mouseWheel", *x, *y, json!({ "deltaX": dx, "deltaY": dy, "modifiers": modifiers })).await
        }
        PersonInput::Key {
            action,
            key,
            code,
            key_code,
            text,
            modifiers,
        } => {
            let key = Key {
                key: key.clone(),
                code: code.clone(),
                vk: *key_code,
                text: text.clone().filter(|t| !t.is_empty()),
                modifiers: *modifiers,
            };
            key_event(tab, &key, *action != Press::Up).await
        }
        PersonInput::Text { text } => tab.cdp.call("Input.insertText", json!({ "text": text }), None).await.map(|_| ()),
        PersonInput::Nav { to } => match to {
            Go::Back => tab.step(-1).await.map(|_| ()),
            Go::Forward => tab.step(1).await.map(|_| ()),
            Go::Reload => tab.reload().await,
        },
    }
}

/// What an action is about: a ref of the last read, or a point of the visible page.
async fn target_of(tab: &Tab, args: &Value) -> Result<Option<Target>, Fail> {
    if let Some(reference) = args["ref"].as_str() {
        return tab.target(reference).map(Some);
    }
    match (args["x"].as_f64(), args["y"].as_f64()) {
        (Some(x), Some(y)) => at_point(tab, x, y).await.map(Some),
        _ => Ok(None),
    }
}

/// Do one action. A cancelled one stops before its next input, never between a press and its
/// release.
pub async fn act(tab: &Tab, args: &Value, cancel: &Cancel) -> Result<Value, Fail> {
    let action = args["action"].as_str().unwrap_or("");
    let target = target_of(tab, args).await?;
    // A point is where the agent meant; a ref is the middle of its element.
    let point = args["ref"].is_null().then(|| args["x"].as_f64().zip(args["y"].as_f64())).flatten();
    match action {
        "scroll" => scroll(tab, args, target.as_ref(), cancel).await,
        "key" => {
            let combo = args["key"].as_str().filter(|k| !k.is_empty()).ok_or_else(|| Fail::new("no_element", "key needs a key"))?;
            let mut at = Value::Null;
            let mut name = String::new();
            if let Some(target) = &target {
                tab.cdp
                    .call("DOM.focus", json!({ "backendNodeId": target.backend }), target.session.as_deref())
                    .await
                    .map_err(|_| gone())?;
                at = locate(tab, target).await?.json();
                name = name_of(tab, target).await;
            }
            cancel.check()?;
            press(tab, &Key::combo(combo)).await?;
            Ok(json!({ "target": at, "name": name, "changed": false }))
        }
        "click" | "hover" | "select" | "type" => {
            let target = target.ok_or_else(|| Fail::new("no_element", format!("{action} needs a ref, or x and y")))?;
            if on_element(tab, &target, DISABLED, &[], true).await? == json!(true) {
                return Err(Fail::new("no_element", "that element is disabled"));
            }
            let place = locate(tab, &target).await?;
            let name = name_of(tab, &target).await;
            let (x, y) = point.unwrap_or_else(|| place.centre());
            cancel.check()?;
            let changed = match action {
                "click" => {
                    click_at(tab, x, y, cancel).await?;
                    false
                }
                "hover" => {
                    mouse(tab, "mouseMoved", x, y, json!({})).await?;
                    false
                }
                "select" => {
                    let wanted = args["text"].as_str().unwrap_or("");
                    on_element(tab, &target, CHOOSE, &[json!(wanted)], true).await? == json!(true)
                }
                _ => return type_into(tab, &target, args, place, name, cancel).await,
            };
            Ok(json!({ "target": place.json(), "name": name, "changed": changed }))
        }
        _ => Err(Fail::new("unsupported", format!("there is no action called {action}"))),
    }
}

async fn scroll(tab: &Tab, args: &Value, target: Option<&Target>, cancel: &Cancel) -> Result<Value, Fail> {
    let dx = args["dx"].as_f64().unwrap_or(0.0);
    let dy = args["dy"].as_f64().unwrap_or(0.0);
    let wheel = dx != 0.0 || dy != 0.0;
    if !wheel && target.is_none() {
        return Err(Fail::new("no_element", "scroll needs dx or dy, or a ref to bring into view"));
    }
    let point = args["ref"].is_null().then(|| args["x"].as_f64().zip(args["y"].as_f64())).flatten();
    let (place, name) = match (target, point) {
        // Bringing the element into view would move the page from under the point.
        (Some(target), Some((x, y))) if wheel => (Some(Place { x, y, w: 0.0, h: 0.0 }), name_of(tab, target).await),
        (Some(target), _) => (Some(locate(tab, target).await?), name_of(tab, target).await),
        (None, _) => (None, String::new()),
    };
    if wheel {
        // The wheel scrolls whatever scrolls under it: the element, or else the page.
        let page = tab.state().await?;
        let (x, y) = match &place {
            Some(place) => scroll::visible_centre(place, page.w, page.h),
            None => scroll::default_point(&scroll::view(tab).await.unwrap_or_default(), page.w, page.h),
        };
        // Without it the scroll still happens; only whether it moved stays unknown.
        let _ = scroll::before(tab, x, y).await;
        cancel.check()?;
        mouse(tab, "mouseWheel", x, y, json!({ "deltaX": dx, "deltaY": dy })).await?;
    }
    Ok(json!({ "target": place.map(|p| p.json()), "name": name, "changed": false, "wheel": wheel }))
}

async fn type_into(
    tab: &Tab,
    target: &Target,
    args: &Value,
    place: Place,
    name: String,
    cancel: &Cancel,
) -> Result<Value, Fail> {
    refuse_password(target)?;
    let field = on_element(tab, target, FIELD, &[], false).await?;
    let object = field["objectId"].as_str().ok_or_else(|| Fail::new("no_element", "that element does not take text"))?;
    let session = target.session.as_deref();
    // The field may be another element than the one named, and that one may be a password.
    let field = describe(tab, json!({ "objectId": object }), session).await?;
    refuse_password(&field)?;
    cancel.check()?;
    let append = args["clear"].as_bool() == Some(false);
    let before = on_element(tab, &field, PREPARE, &[json!(append)], true).await?;
    let words = args["text"].as_str().unwrap_or("");
    if words.is_empty() {
        if !append && before.as_str().is_some_and(|b| !b.is_empty()) {
            press(tab, &Key::named("Delete")).await?;
        }
    } else {
        tab.cdp.call("Input.insertText", json!({ "text": words }), None).await?;
    }
    let after = on_element(tab, &field, VALUE, &[], true).await?;
    if args["submit"].as_bool() == Some(true) {
        cancel.check()?;
        press(tab, &Key::named("Enter")).await?;
    }
    let place = if field.backend == target.backend {
        place
    } else {
        locate(tab, &field).await.unwrap_or(place)
    };
    Ok(json!({ "target": place.json(), "name": name, "changed": before != after }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quad_becomes_a_box() {
        let quad = [10.0, 20.0, 110.0, 20.0, 110.0, 60.0, 10.0, 60.0].map(|n| json!(n));
        assert_eq!(place_of(&quad), Some(Place { x: 10.0, y: 20.0, w: 100.0, h: 40.0 }));
        assert_eq!(place_of(&quad).unwrap().centre(), (60.0, 40.0));
        assert_eq!(place_of(&quad[..4]), None);
    }

    #[test]
    fn keys_and_combinations() {
        let enter = Key::named("Enter");
        assert_eq!((enter.vk, enter.text.as_deref()), (13, Some("\r")));
        let a = Key::named("a");
        assert_eq!((a.code.as_str(), a.vk, a.text.as_deref()), ("KeyA", 65, Some("a")));
        assert_eq!(Key::named(".").vk, 0, "no key code is made up");
        let combo = Key::combo("Control+Shift+Tab");
        assert_eq!((combo.key.as_str(), combo.modifiers), ("Tab", 10));
        let select_all = Key::combo("Meta+a");
        assert_eq!((select_all.modifiers, select_all.text.clone()), (4, None), "a held key makes no text");
        assert_eq!(select_all.command(), Some("selectAll"));
        assert_eq!(Key::combo("Control+Shift+z").command(), Some("redo"));
        assert_eq!(Key::combo("Shift+A").text.as_deref(), Some("A"));
        assert_eq!(Key::combo("Shift+A").command(), None);
        assert_eq!(Key::combo("+").key, "+");
        assert_eq!(Key::named("Space").code, "Space");
    }

    #[test]
    fn a_password_field_is_refused_before_anything_is_sent() {
        let target = Target {
            session: None,
            backend: 1,
            role: "textbox".into(),
            tag: "input".into(),
            password: true,
        };
        assert_eq!(refuse_password(&target).unwrap_err().code, "refused");
    }

    /// Clicks on a page that answers every request, cancelling once it is asked for `at`.
    /// Answers how the click ended and the mouse events that reached the page.
    async fn click_cancelled_at(at: &'static str) -> (Result<(), Fail>, Vec<String>) {
        use super::super::{Key as Conversation, cancel::Calls, cdp::Cdp};
        use std::sync::{Arc, Mutex, OnceLock, atomic::{AtomicI32, Ordering}};

        let calls = Arc::new(Calls::default());
        let key = Conversation { agent_id: "a".into(), topic_id: "t".into() };
        let sent = Arc::new(Mutex::new(vec![]));
        let page: Arc<OnceLock<Arc<Cdp>>> = Arc::default();
        let next = AtomicI32::new(1);
        let cdp = Cdp::new(
            Arc::new({
                let (calls, key, sent, page) = (calls.clone(), key.clone(), sent.clone(), page.clone());
                move |bytes| {
                    let message: Value = serde_json::from_slice(&bytes).unwrap();
                    let kind = message["params"]["type"].as_str().unwrap_or_default().to_string();
                    if kind == at {
                        calls.cancel(&key, "c1");
                    }
                    sent.lock().unwrap().push(kind);
                    page.get().unwrap().deliver(json!({ "id": message["id"], "result": {} }).to_string().as_bytes());
                    Ok(())
                }
            }),
            Arc::new(move || Some(next.fetch_add(1, Ordering::Relaxed))),
        );
        page.set(cdp.clone()).unwrap_or_else(|_| panic!("set once"));
        let (cancel, _running) = calls.begin(&key, "c1");
        let ended = click_at(&Tab::for_tests(cdp), 5.0, 5.0, &cancel).await;
        let sent = sent.lock().unwrap().clone();
        (ended, sent)
    }

    #[tokio::test]
    async fn a_cancelled_click_never_leaves_the_button_down() {
        let (ended, sent) = click_cancelled_at("mouseMoved").await;
        assert_eq!(ended.unwrap_err().code, "cancelled");
        assert_eq!(sent, ["mouseMoved"], "nothing is pressed after the cancel");

        let (ended, sent) = click_cancelled_at("mousePressed").await;
        assert!(ended.is_ok());
        assert_eq!(sent, ["mouseMoved", "mousePressed", "mouseReleased"]);
    }

    #[test]
    fn a_page_answer_names_its_failure() {
        assert_eq!(refusal("no_element: that field cannot be edited").unwrap().code, "no_element");
        assert!(refusal("hello: world").is_none());
    }
}
